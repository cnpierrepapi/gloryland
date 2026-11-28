# GLORYLAND on Railway: one service runs the 15-minute clock, the AI leaders, the feed posts, the market keeper
# and the website. Three stages: the engine's command line (Rust), the 3D site (Vite), then the Node runtime.

FROM rust:1-slim AS engine
WORKDIR /src
COPY . .
RUN cargo build --release --locked -p glory_run

FROM node:24-slim AS site
ENV PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD=1
WORKDIR /src
COPY web/package.json web/package-lock.json web/
RUN cd web && npm ci
COPY web web
COPY plugins/market/ui plugins/market/ui
RUN cd web && npx vite build

FROM node:24-slim
WORKDIR /app
COPY runner/package.json runner/package-lock.json runner/
RUN cd runner && npm ci --omit=dev
COPY plugins/market/keeper/package.json plugins/market/keeper/package-lock.json plugins/market/keeper/
RUN cd plugins/market/keeper && npm ci --omit=dev
COPY runner/src runner/src
COPY plugins/market/keeper/src plugins/market/keeper/src
COPY --from=engine /src/target/release/glory_run /usr/local/bin/glory_run
COPY --from=site /src/web/dist web/dist
ENV NODE_ENV=production \
    GLORY_RUN=/usr/local/bin/glory_run \
    GLORY_WEB_DIST=/app/web/dist \
    GLORY_STATE=/data \
    GLORY_CHAIN=solana \
    GLORY_PLUGINS=/app/plugins/market/keeper/src/keeper.ts
WORKDIR /app/runner
CMD ["node", "src/main.ts"]
