FROM node:lts-bookworm-slim@sha256:7aca44a7e957ff8170d0ea1fcfdc4c5828cd31927abd829007d4e5b668ad207e
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && apt-get clean
WORKDIR /fixture
COPY package*.json ./
RUN npm ci --no-audit --no-fund
COPY contract.mjs *.wasm glue.js ./
USER node
