FROM alpine:3.22
# The secret is only mounted for this RUN step; only its hash is written to the image.
RUN --mount=type=secret,id=token,required=true \
    sha256sum /run/secrets/token | cut -d' ' -f1 > /token.sha && uname -m > /arch
