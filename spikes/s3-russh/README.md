# Spike S3: russh interoperability

Checks the `russh` SSH client against the OpenSSH servers of supported Linux distributions:
host-key types and fingerprints, user-key types, exec/argv quoting, `sudo`, a 2 GiB stream,
and a one-hop jump host. Result: pass on OpenSSH 8.2–10.2 (Ubuntu 20.04–26.04, Debian 12–13,
AlmaLinux 9–10).

Run (needs Docker; uses only throwaway local containers and throwaway keys):

```sh
W=/tmp/s3 && mkdir -p $W/keys && cd $W/keys
ssh-keygen -q -N '' -t ed25519        -f id_ed25519
ssh-keygen -q -N '' -t ecdsa -b 256   -f id_ecdsa256
ssh-keygen -q -N '' -t rsa   -b 3072  -f id_rsa3072
ssh-keygen -q -N '' -t rsa   -b 2048  -f id_rsa2048
cat id_*.pub > authorized_keys
# Build the server images: copy servers/* and authorized_keys into one build context, then
#   docker build --build-arg BASE=ubuntu:24.04 -f Dockerfile.debian -t s3-ubuntu2404 .
#   docker build --build-arg BASE=almalinux:9 --build-arg POLICY=FUTURE -f Dockerfile.alma -t s3-alma9-future .
#   (names expected by run.sh: s3-ubuntu2004/2204/2404/2604, s3-debian12/13, s3-alma9, s3-alma9-future, s3-alma10)
cd - && CARGO_TARGET_DIR=$W/target cargo build --release
./run.sh $W
```
