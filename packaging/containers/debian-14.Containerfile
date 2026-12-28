FROM docker.io/library/debian:forky@sha256:d284dd278f6a1c62dccd4ec5f6a3fe6a4f332ffc73a9d9cc402886177026e754
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    build-essential ca-certificates curl dpkg-dev git lintian && rm -rf /var/lib/apt/lists/*
