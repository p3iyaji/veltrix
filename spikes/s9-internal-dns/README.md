# Spike S9: DNS on internal networks

Probes DNS resolution and egress from a Docker `--internal` network (service names, external
names, a reach-proof TXT lookup, direct DNS, HTTPS, host.docker.internal, metadata IP), compared
with an egress network, plus two fallback resolvers.

Result on Docker Desktop 4.93: no leak; the engine self-tests each runtime and applies a fallback
resolver if a runtime leaks.

```sh
docker build -t s9-probe -f Dockerfile.probe .
./run.sh /tmp/s9
```
