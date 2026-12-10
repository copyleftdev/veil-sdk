FROM node:22-bookworm-slim
WORKDIR /fixture
COPY package*.json ./
RUN npm ci --no-audit --no-fund
COPY contract.mjs *.wasm glue.js ./
USER node
