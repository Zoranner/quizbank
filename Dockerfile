FROM rust:1-bookworm AS builder

WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY migrations ./migrations
RUN cargo build --release --locked

FROM debian:bookworm-slim

RUN useradd --create-home --uid 10001 app \
  && mkdir -p /app/data \
  && chown -R app:app /app
WORKDIR /app
COPY --from=builder /src/target/release/quizbank /usr/local/bin/quizbank
USER app

EXPOSE 8080
CMD ["quizbank"]
