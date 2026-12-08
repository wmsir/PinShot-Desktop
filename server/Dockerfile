FROM alpine:3.20

RUN apk add --no-cache nodejs ca-certificates \
    && addgroup -S pinshot \
    && adduser -S -G pinshot pinshot \
    && mkdir -p /app /data \
    && chown -R pinshot:pinshot /app /data

WORKDIR /app
COPY license_server.mjs /app/license_server.mjs

ENV NODE_ENV=production \
    HOST=0.0.0.0 \
    PORT=8788 \
    PINSHOT_LICENSE_STORE_PATH=/data/licenses.json \
    PINSHOT_TRUST_PROXY=1

USER pinshot
EXPOSE 8788

HEALTHCHECK --interval=30s --timeout=5s --start-period=5s --retries=3 \
    CMD node -e "fetch('http://127.0.0.1:' + (process.env.PORT || 8788) + '/healthz').then(r => process.exit(r.ok ? 0 : 1)).catch(() => process.exit(1))"

CMD ["node", "/app/license_server.mjs"]
