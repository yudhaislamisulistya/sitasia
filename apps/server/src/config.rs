use std::env;
use std::path::PathBuf;

/// Storage backend mode for PDF and attachment blobs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageBackend {
    Local {
        path: PathBuf,
    },
    S3 {
        endpoint: String,
        region: String,
        bucket: String,
        access_key: String,
        secret_key: String,
    },
}

/// Server runtime configuration loaded from environment variables.
#[derive(Debug, Clone)]
pub struct Config {
    pub port: u16,
    pub database_url: String,
    pub jwt_secret: String,
    pub storage: StorageBackend,
    pub grobid_url: Option<String>,
    pub allow_registration: bool,
    pub cors_allowed_origins: Vec<String>,
    pub static_dir: Option<PathBuf>,
    pub max_upload_bytes: usize,
    pub auth_rate_limit_per_min: usize,
    pub trust_proxy_headers: bool,
    pub semantic_scholar_api_key: Option<String>,
}

impl Config {
    /// Load configuration from process environment variables.
    pub fn from_env() -> Result<Self, String> {
        let port = env::var("SITASIA_PORT")
            .ok()
            .and_then(|v| v.parse::<u16>().ok())
            .unwrap_or(8080);

        let database_url = env::var("DATABASE_URL")
            .map_err(|_| "DATABASE_URL environment variable is required".to_string())?;

        let jwt_secret = env::var("JWT_SECRET")
            .map_err(|_| "JWT_SECRET environment variable is required".to_string())?;
        if jwt_secret.len() < 16 {
            return Err("JWT_SECRET must be at least 16 characters long".to_string());
        }

        let storage_mode = env::var("STORAGE_BACKEND")
            .unwrap_or_else(|_| "local".to_string())
            .to_ascii_lowercase();

        let storage = match storage_mode.as_str() {
            "local" => StorageBackend::Local {
                path: PathBuf::from(
                    env::var("LOCAL_STORAGE_PATH").unwrap_or_else(|_| "/data/blobs".to_string()),
                ),
            },
            "s3" => {
                let endpoint = env::var("S3_ENDPOINT")
                    .map_err(|_| "S3_ENDPOINT is required when STORAGE_BACKEND=s3".to_string())?;
                let region = env::var("S3_REGION").unwrap_or_else(|_| "us-east-1".to_string());
                let bucket = env::var("S3_BUCKET")
                    .map_err(|_| "S3_BUCKET is required when STORAGE_BACKEND=s3".to_string())?;
                let access_key = env::var("S3_ACCESS_KEY")
                    .map_err(|_| "S3_ACCESS_KEY is required when STORAGE_BACKEND=s3".to_string())?;
                let secret_key = env::var("S3_SECRET_KEY")
                    .map_err(|_| "S3_SECRET_KEY is required when STORAGE_BACKEND=s3".to_string())?;
                StorageBackend::S3 {
                    endpoint: endpoint.trim_end_matches('/').to_string(),
                    region,
                    bucket,
                    access_key,
                    secret_key,
                }
            }
            other => {
                return Err(format!(
                    "Unsupported STORAGE_BACKEND '{other}' (expected 'local' or 's3')"
                ))
            }
        };

        let grobid_url = env::var("GROBID_URL")
            .ok()
            .map(|v| v.trim().trim_end_matches('/').to_string())
            .filter(|v| !v.is_empty());

        let allow_registration = env::var("ALLOW_REGISTRATION")
            .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes"))
            .unwrap_or(true);

        let cors_allowed_origins = env::var("CORS_ALLOWED_ORIGINS")
            .ok()
            .map(|raw| {
                raw.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();

        let static_dir = env::var("STATIC_DIR")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);

        let max_upload_bytes = env::var("MAX_UPLOAD_BYTES")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(100 * 1024 * 1024);

        let auth_rate_limit_per_min = env::var("AUTH_RATE_LIMIT_PER_MIN")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(60);

        let trust_proxy_headers = env::var("TRUST_PROXY_HEADERS")
            .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes"))
            .unwrap_or(false);

        let semantic_scholar_api_key = env::var("SEMANTIC_SCHOLAR_API_KEY")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());

        Ok(Self {
            port,
            database_url,
            jwt_secret,
            storage,
            grobid_url,
            allow_registration,
            cors_allowed_origins,
            static_dir,
            max_upload_bytes,
            auth_rate_limit_per_min,
            trust_proxy_headers,
            semantic_scholar_api_key,
        })
    }
}
