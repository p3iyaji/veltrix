# syntax=docker/dockerfile:1
FROM --platform=$BUILDPLATFORM node:22 AS assets
RUN npm ci && \
    npm run build
FROM php:8.4-fpm
RUN <<EOF
apt-get update
EOF
EXPOSE 8080 9000/tcp
CMD ["php", "artisan", "serve"]
