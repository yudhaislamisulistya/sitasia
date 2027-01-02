FROM node:22-bookworm-slim AS build
WORKDIR /page
COPY src src
COPY static static
RUN node src/build.mjs

FROM nginx:1.28-alpine
COPY nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=build /page/dist /usr/share/nginx/html
