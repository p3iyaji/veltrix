FROM alpine:3.22
# Busts BuildKit's cache when the secret *version* changes; the value itself never appears.
ARG VELTRIX_SECRET_VERSIONS=unset
RUN --mount=type=secret,id=token,required=true \
    sha256sum /run/secrets/token | cut -d' ' -f1 > /token.sha && uname -m > /arch
