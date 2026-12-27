use async_trait::async_trait;
use bytes::Bytes;
use chrono::{DateTime, Utc};
use hmac::{Hmac, Mac};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, CONTENT_LENGTH, RANGE};
use reqwest::{Client, Method, StatusCode};
use sha2::{Digest, Sha256};

use super::{blob_storage_key, validate_sha256_hex, BlobStore};
use crate::error::{ApiError, ApiResult};

type HmacSha256 = Hmac<Sha256>;

fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC accepts keys of any size");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

/// Compute AWS Signature Version 4 headers (`host`, `x-amz-date`, `x-amz-content-sha256`,
/// `authorization`) for path-style S3/MinIO requests.
#[allow(clippy::too_many_arguments)]
pub fn sign_s3_headers(
    method: &str,
    host: &str,
    canonical_uri: &str,
    region: &str,
    access_key: &str,
    secret_key: &str,
    payload_hash: &str,
    now: DateTime<Utc>,
) -> HeaderMap {
    let amz_date = now.format("%Y%m%dT%H%M%SZ").to_string();
    let date_stamp = now.format("%Y%m%d").to_string();

    let canonical_headers = format!(
        "host:{host}\nx-amz-content-sha256:{payload_hash}\nx-amz-date:{amz_date}\n"
    );
    let signed_headers = "host;x-amz-content-sha256;x-amz-date";
    let canonical_request = format!(
        "{method}\n{canonical_uri}\n\n{canonical_headers}\n{signed_headers}\n{payload_hash}"
    );
    let credential_scope = format!("{date_stamp}/{region}/s3/aws4_request");
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{credential_scope}\n{}",
        sha256_hex(canonical_request.as_bytes())
    );

    let k_date = hmac_sha256(format!("AWS4{secret_key}").as_bytes(), date_stamp.as_bytes());
    let k_region = hmac_sha256(&k_date, region.as_bytes());
    let k_service = hmac_sha256(&k_region, b"s3");
    let k_signing = hmac_sha256(&k_service, b"aws4_request");
    let signature = hex::encode(hmac_sha256(&k_signing, string_to_sign.as_bytes()));

    let authorization = format!(
        "AWS4-HMAC-SHA256 Credential={access_key}/{credential_scope}, SignedHeaders={signed_headers}, Signature={signature}"
    );

    let mut headers = HeaderMap::new();
    if let Ok(v) = HeaderValue::from_str(&amz_date) {
        headers.insert(HeaderName::from_static("x-amz-date"), v);
    }
    if let Ok(v) = HeaderValue::from_str(payload_hash) {
        headers.insert(HeaderName::from_static("x-amz-content-sha256"), v);
    }
    if let Ok(v) = HeaderValue::from_str(&authorization) {
        headers.insert(HeaderName::from_static("authorization"), v);
    }
    headers
}

/// S3-compatible (AWS S3, MinIO, R2, Wasabi) content-addressed blob storage
/// using path-style URLs and AWS SigV4 request signing.
#[derive(Debug, Clone)]
pub struct S3BlobStore {
    client: Client,
    endpoint: String,
    host: String,
    region: String,
    bucket: String,
    access_key: String,
    secret_key: String,
}

impl S3BlobStore {
    pub fn new(
        endpoint: String,
        region: String,
        bucket: String,
        access_key: String,
        secret_key: String,
    ) -> ApiResult<Self> {
        let parsed = reqwest::Url::parse(&endpoint)
            .map_err(|e| ApiError::bad_request(format!("Invalid S3_ENDPOINT: {e}")))?;
        let host = match (parsed.host_str(), parsed.port()) {
            (Some(h), Some(p)) => format!("{h}:{p}"),
            (Some(h), None) => h.to_string(),
            (None, _) => return Err(ApiError::bad_request("S3_ENDPOINT missing host")),
        };
        Ok(Self {
            client: Client::new(),
            endpoint: endpoint.trim_end_matches('/').to_string(),
            host,
            region,
            bucket,
            access_key,
            secret_key,
        })
    }

    fn url_and_uri(&self, key: &str) -> (String, String) {
        let uri = format!("/{}/{}", self.bucket, key);
        let url = format!("{}{}", self.endpoint, uri);
        (url, uri)
    }

    fn signed_request(
        &self,
        method: Method,
        key: &str,
        payload_hash: &str,
    ) -> reqwest::RequestBuilder {
        let (url, uri) = self.url_and_uri(key);
        let headers = sign_s3_headers(
            method.as_str(),
            &self.host,
            &uri,
            &self.region,
            &self.access_key,
            &self.secret_key,
            payload_hash,
            Utc::now(),
        );
        self.client.request(method, url).headers(headers)
    }
}

fn parse_total_from_content_range(header_val: &str) -> Option<u64> {
    let (_, total) = header_val.rsplit_once('/')?;
    total.trim().parse::<u64>().ok()
}

#[async_trait]
impl BlobStore for S3BlobStore {
    async fn exists(&self, sha256: &str) -> ApiResult<bool> {
        let valid = validate_sha256_hex(sha256)?;
        let key = blob_storage_key(&valid);
        let empty_hash = sha256_hex(b"");
        let resp = self
            .signed_request(Method::HEAD, &key, &empty_hash)
            .send()
            .await
            .map_err(|e| ApiError::internal(format!("S3 HEAD failed: {e}")))?;

        match resp.status() {
            StatusCode::OK => Ok(true),
            StatusCode::NOT_FOUND => Ok(false),
            status => Err(ApiError::internal(format!("S3 HEAD returned {status}"))),
        }
    }

    async fn put(&self, sha256: &str, data: Bytes) -> ApiResult<String> {
        let valid = validate_sha256_hex(sha256)?;
        let key = blob_storage_key(&valid);
        if self.exists(&valid).await? {
            return Ok(key);
        }

        let payload_hash = sha256_hex(&data);
        let resp = self
            .signed_request(Method::PUT, &key, &payload_hash)
            .header(CONTENT_LENGTH, data.len())
            .body(data)
            .send()
            .await
            .map_err(|e| ApiError::internal(format!("S3 PUT failed: {e}")))?;

        if !resp.status().is_success() {
            return Err(ApiError::internal(format!(
                "S3 PUT returned {}",
                resp.status()
            )));
        }
        Ok(key)
    }

    async fn get(&self, sha256: &str) -> ApiResult<Bytes> {
        let valid = validate_sha256_hex(sha256)?;
        let key = blob_storage_key(&valid);
        let empty_hash = sha256_hex(b"");
        let resp = self
            .signed_request(Method::GET, &key, &empty_hash)
            .send()
            .await
            .map_err(|e| ApiError::internal(format!("S3 GET failed: {e}")))?;

        match resp.status() {
            StatusCode::OK => resp
                .bytes()
                .await
                .map_err(|e| ApiError::internal(format!("S3 body read failed: {e}"))),
            StatusCode::NOT_FOUND => Err(ApiError::not_found("Blob not found")),
            status => Err(ApiError::internal(format!("S3 GET returned {status}"))),
        }
    }

    async fn get_range(
        &self,
        sha256: &str,
        start: u64,
        end_inclusive: u64,
    ) -> ApiResult<(Bytes, u64)> {
        let valid = validate_sha256_hex(sha256)?;
        let key = blob_storage_key(&valid);
        let empty_hash = sha256_hex(b"");
        let range_hdr = format!("bytes={start}-{end_inclusive}");
        let resp = self
            .signed_request(Method::GET, &key, &empty_hash)
            .header(RANGE, range_hdr)
            .send()
            .await
            .map_err(|e| ApiError::internal(format!("S3 range GET failed: {e}")))?;

        match resp.status() {
            StatusCode::PARTIAL_CONTENT => {
                let total = resp
                    .headers()
                    .get("content-range")
                    .and_then(|v| v.to_str().ok())
                    .and_then(parse_total_from_content_range)
                    .unwrap_or(end_inclusive + 1);
                let bytes = resp
                    .bytes()
                    .await
                    .map_err(|e| ApiError::internal(format!("S3 range body read failed: {e}")))?;
                Ok((bytes, total))
            }
            StatusCode::OK => {
                let bytes = resp
                    .bytes()
                    .await
                    .map_err(|e| ApiError::internal(format!("S3 range body read failed: {e}")))?;
                let total = bytes.len() as u64;
                if start >= total {
                    return Err(ApiError::RangeNotSatisfiable(total));
                }
                let clamped = end_inclusive.min(total - 1);
                Ok((bytes.slice(start as usize..=clamped as usize), total))
            }
            StatusCode::RANGE_NOT_SATISFIABLE => {
                let total = self.size(&valid).await.unwrap_or(0);
                Err(ApiError::RangeNotSatisfiable(total))
            }
            StatusCode::NOT_FOUND => Err(ApiError::not_found("Blob not found")),
            status => Err(ApiError::internal(format!("S3 range GET returned {status}"))),
        }
    }

    async fn size(&self, sha256: &str) -> ApiResult<u64> {
        let valid = validate_sha256_hex(sha256)?;
        let key = blob_storage_key(&valid);
        let empty_hash = sha256_hex(b"");
        let resp = self
            .signed_request(Method::HEAD, &key, &empty_hash)
            .send()
            .await
            .map_err(|e| ApiError::internal(format!("S3 HEAD failed: {e}")))?;

        match resp.status() {
            StatusCode::OK => Ok(resp.content_length().unwrap_or(0)),
            StatusCode::NOT_FOUND => Err(ApiError::not_found("Blob not found")),
            status => Err(ApiError::internal(format!("S3 HEAD returned {status}"))),
        }
    }

    async fn delete(&self, sha256: &str) -> ApiResult<()> {
        let valid = validate_sha256_hex(sha256)?;
        let key = blob_storage_key(&valid);
        let empty_hash = sha256_hex(b"");
        let resp = self
            .signed_request(Method::DELETE, &key, &empty_hash)
            .send()
            .await
            .map_err(|e| ApiError::internal(format!("S3 DELETE failed: {e}")))?;

        if resp.status().is_success() || resp.status() == StatusCode::NOT_FOUND {
            Ok(())
        } else {
            Err(ApiError::internal(format!(
                "S3 DELETE returned {}",
                resp.status()
            )))
        }
    }
}
