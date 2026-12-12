FROM node:22-bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && apt-get clean
WORKDIR /fixture
COPY package*.json ./
RUN npm ci --no-audit --no-fund
COPY contract.mjs *.wasm glue.js ./
USER node
