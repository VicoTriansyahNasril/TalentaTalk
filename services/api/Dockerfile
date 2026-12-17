# Build context: repository root (needs contracts/proto).
#   docker build -f services/api/Dockerfile -t talentatalk-api .
FROM rust:1-bookworm AS build
RUN apt-get update && apt-get install -y --no-install-recommends protobuf-compiler && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY contracts/proto contracts/proto
COPY services/api services/api
WORKDIR /src/services/api
RUN cargo build --release --locked

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 app
COPY --from=build /src/services/api/target/release/talentatalk-api /usr/local/bin/talentatalk-api
USER app
ENV API_ADDR=0.0.0.0:8200
EXPOSE 8200
CMD ["talentatalk-api"]
