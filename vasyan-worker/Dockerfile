FROM node:24-slim AS build
WORKDIR /app

COPY package.json package-lock.json ./
RUN npm ci

COPY tsconfig.json ./
COPY src ./src

RUN ./node_modules/.bin/esbuild src/index.ts \
  --bundle \
  --format=esm \
  --platform=neutral \
  --target=es2022 \
  --outfile=dist/worker.mjs

FROM node:24-slim AS runtime
WORKDIR /app

ENV NODE_ENV=production
ENV PORT=8787
ENV DB_PATH=/data/liner-db.sqlite

COPY --from=build /app/dist/worker.mjs ./dist/worker.mjs
COPY railway/server.mjs ./railway/server.mjs
COPY railway/d1-http.mjs ./railway/d1-http.mjs
COPY schema.sql ./schema.sql

RUN mkdir -p /data

EXPOSE 8787
CMD ["node", "railway/server.mjs"]
