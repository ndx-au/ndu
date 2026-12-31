# Staging and preview presets

Copyable Sleepi and reverse-proxy recipes for idle development, staging and
preview environments. Each preset uses loopback listeners (`127.0.0.1`), an
explicit idle timeout (`idle.after_seconds`), a read-only health probe
(`ready.probe`), a confirmed absence probe (`ready.absent_probe`), optional
Linux Resource Cop startup admission (`admission`), and a clean rollback path.

Complete the eligibility checklist in [setup](setup.md) before enabling
automatic sleep on any service. Validate every file with
`sleepi --validate-config /etc/sleepi/config.json` before reloading the daemon.

## 1. Idle dev or staging web app (Caddy)

Use for browser-accessed staging and preview apps where visitors can click the
Sleepi wake page and wait for startup.

- **Idle timeout:** `idle.after_seconds: 900` (15 minutes), `wake.min_awake_seconds: 900`
- **Health probe:** HTTP `GET /healthz` returning 2xx when ready
- **Startup admission:** optional Resource Cop lease (keep `ready.deadline_seconds`
  within `1..=55` so startup fits inside the 60-second lease)

```json
{
  "services": [
    {
      "id": "staging-web",
      "listen": "127.0.0.1:8081",
      "upstream": "http://127.0.0.1:3001",
      "idle": {
        "probe": {"type": "command", "argv": ["/etc/sleepi/svc/staging-web/idle.sh"]},
        "after_seconds": 900,
        "poll_seconds": 60,
        "timeout_seconds": 5,
        "veto_inflight_requests": true
      },
      "wake": {"min_awake_seconds": 900},
      "start": {"argv": ["/etc/sleepi/svc/staging-web/start.sh"]},
      "stop": {"argv": ["/etc/sleepi/svc/staging-web/stop.sh"]},
      "ready": {
        "probe": {"type": "http", "url": "http://127.0.0.1:3001/healthz"},
        "absent_probe": {"argv": ["/etc/sleepi/svc/staging-web/absent.sh"]},
        "deadline_seconds": 45
      },
      "admission": {
        "socket": "/run/example/resource-cop/daemon.sock",
        "memory_bytes": 1073741824,
        "destination": "/var/lib/sleepi/scratch/staging-web",
        "expected_bytes": 134217728,
        "wait_seconds": 30
      },
      "on_boot": "asleep"
    }
  ]
}
```

### Caddy route

Point public HTTPS traffic at the Sleepi front door (`127.0.0.1:8081`) rather
than directly at the app port (`127.0.0.1:3001`). Do not intercept `503`
responses, because Sleepi uses `503` to serve the wake and progress pages.

```caddyfile
staging-web.example.com {
    reverse_proxy 127.0.0.1:8081 {
        flush_interval -1
    }
}
```

## 2. Staging API service (nginx)

Use for staging or preview APIs whose callers either tolerate Sleepi's `503`
wake response or pre-warm the service via `sleepi wake staging-api` before
running integration checks. Automated webhooks or clients that cannot handle a
`503` wake page block automatic sleep.

- **Idle timeout:** `idle.after_seconds: 600` (10 minutes), `wake.min_awake_seconds: 600`
- **Health probe:** HTTP `GET /readyz` returning 2xx after database and cache
  connections succeed
- **Startup admission:** 512 MiB memory estimate and 20-second queue wait

```json
{
  "services": [
    {
      "id": "staging-api",
      "listen": "127.0.0.1:8082",
      "upstream": "http://127.0.0.1:4001",
      "idle": {
        "probe": {"type": "http", "url": "http://127.0.0.1:4001/internal/idle"},
        "after_seconds": 600,
        "poll_seconds": 30,
        "timeout_seconds": 5,
        "veto_inflight_requests": true
      },
      "wake": {"min_awake_seconds": 600},
      "start": {"argv": ["/etc/sleepi/svc/staging-api/start.sh"]},
      "stop": {"argv": ["/etc/sleepi/svc/staging-api/stop.sh"]},
      "ready": {
        "probe": {"type": "http", "url": "http://127.0.0.1:4001/readyz"},
        "absent_probe": {"argv": ["/etc/sleepi/svc/staging-api/absent.sh"]},
        "deadline_seconds": 40
      },
      "admission": {
        "socket": "/run/example/resource-cop/daemon.sock",
        "memory_bytes": 536870912,
        "destination": "/var/lib/sleepi/scratch/staging-api",
        "expected_bytes": 67108864,
        "wait_seconds": 20
      },
      "on_boot": "asleep"
    }
  ]
}
```

### nginx route

Keep proxy timeouts above normal request duration and pass `503` responses from
Sleepi straight through without `proxy_intercept_errors`.

```nginx
server {
    listen 443 ssl http2;
    server_name staging-api.example.com;

    location / {
        proxy_pass http://127.0.0.1:8082;
        proxy_http_version 1.1;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_read_timeout 120s;
        proxy_intercept_errors off;
    }
}
```

## 3. Operator console (Caddy or nginx with WebSockets)

Use for internal admin dashboards, metrics consoles or dev UIs used
intermittently during debugging sessions.

- **Idle timeout:** `idle.after_seconds: 1800` (30 minutes),
  `wake.min_awake_seconds: 1800` so an active debugging session stays awake
- **WebSockets:** Sleepi proxies WebSocket upgrades (`101 Switching Protocols`)
  and clears the HTTP request veto once established; have `idle.probe` inspect
  live console sessions or recent socket activity so an open console stays awake
- **Startup admission:** omit `admission` on standalone hosts without Resource Cop

```json
{
  "services": [
    {
      "id": "staging-console",
      "listen": "127.0.0.1:8083",
      "upstream": "http://127.0.0.1:5001",
      "idle": {
        "probe": {"type": "command", "argv": ["/etc/sleepi/svc/staging-console/idle.sh"]},
        "after_seconds": 1800,
        "poll_seconds": 60,
        "timeout_seconds": 5,
        "veto_inflight_requests": true
      },
      "wake": {"min_awake_seconds": 1800},
      "start": {"argv": ["/etc/sleepi/svc/staging-console/start.sh"]},
      "stop": {"argv": ["/etc/sleepi/svc/staging-console/stop.sh"]},
      "ready": {
        "probe": {"type": "http", "url": "http://127.0.0.1:5001/healthz"},
        "absent_probe": {"argv": ["/etc/sleepi/svc/staging-console/absent.sh"]},
        "deadline_seconds": 60
      },
      "on_boot": "asleep"
    }
  ]
}
```

### Proxy snippets for WebSocket consoles

Caddy forwards WebSocket upgrades automatically:

```caddyfile
staging-console.example.com {
    reverse_proxy 127.0.0.1:8083
}
```

nginx requires explicit `Upgrade` and `Connection` headers:

```nginx
map $http_upgrade $connection_upgrade {
    default upgrade;
    ''      close;
}

server {
    listen 443 ssl http2;
    server_name staging-console.example.com;

    location / {
        proxy_pass http://127.0.0.1:8083;
        proxy_http_version 1.1;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection $connection_upgrade;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_read_timeout 3600s;
        proxy_intercept_errors off;
    }
}
```

## Verify before cutover

1. Validate syntax and constraints:
   ```sh
   sleepi --validate-config /etc/sleepi/config.json
   ```
2. Check idle decisions without stopping anything:
   ```sh
   sleepi --config /etc/sleepi/config.json --check
   ```
3. Confirm startup admission or standalone state passively:
   ```sh
   sleepi --config /etc/sleepi/config.json status
   ```

## Rollback

Revert a service to direct reverse-proxy routing without losing application
state:

1. Wait for any in-flight start or stop action to settle (`sleepi --config /etc/sleepi/config.json status`).
2. Start the upstream service directly through its service manager (for example,
   `systemctl start <unit>` or `docker compose up -d`) and verify its direct
   health probe (`curl -fsS http://127.0.0.1:<upstream-port>/healthz`).
3. Update the Caddy or nginx `reverse_proxy` / `proxy_pass` target from the
   Sleepi `listen` port back to the upstream port, then reload the proxy.
4. Remove the service object (or only its `admission` block if rolling back
   capacity gating alone) from `/etc/sleepi/config.json`, run
   `sleepi --validate-config /etc/sleepi/config.json`, and restart Sleepi. Keep
   the state directory intact until direct operation is verified.
