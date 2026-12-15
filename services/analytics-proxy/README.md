# Analytics Proxy (Cloudflare Worker -> PostHog EU)

A minimal, reusable Cloudflare Worker reverse proxy hosted on `t.divyang.dev` that forwards analytics traffic to PostHog EU (`eu.i.posthog.com` and `eu-assets.i.posthog.com`).

It works for all your apps at once:
- **Mushak** (`POST /i/v0/e/` via WinHTTP)
- **Shruti** (`POST /i/v0/e/` via .NET `HttpClient`)
- **ClinchCV / future web apps** (`posthog-js` using `api_host: "https://t.divyang.dev"` and `ui_host: "https://eu.posthog.com"`)

## Test locally

```powershell
node --test services/analytics-proxy/src/worker.test.mjs
```

## Deploy options

### Option 1: Terraform / OpenTofu IaC (`infra/`)

Declarative Infrastructure as Code for the Cloudflare Worker script, plain-text bindings, and `t.divyang.dev` custom domain lives in [`infra/`](infra/).

```powershell
cd services/analytics-proxy/infra
Copy-Item terraform.tfvars.example terraform.tfvars
# Edit terraform.tfvars with your Cloudflare Account ID
$env:CLOUDFLARE_API_TOKEN = "<token with Workers Scripts:Edit + Zone:Read + Workers Routes:Edit>"
terraform init
terraform plan
terraform apply
```

If you already deployed the Worker via Wrangler, import existing state first so Terraform adopts it cleanly:

```powershell
terraform import cloudflare_workers_script.analytics_proxy "<account_id>/divyang-analytics-proxy"
# Find the custom domain ID from Cloudflare API / dashboard if needed:
terraform import cloudflare_workers_custom_domain.analytics_proxy "<account_id>/<custom_domain_id>"
```

### Option 2: Wrangler CLI (or GitHub Actions)

```powershell
cd services/analytics-proxy
npx wrangler login
npx wrangler deploy
```

Pushes to `main` touching `services/analytics-proxy/**` also run `.github/workflows/analytics-proxy.yml`, which tests the Worker, validates the Terraform IaC, and deploys automatically if `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID` GitHub Actions secrets are set.

Verify routing:

```powershell
Invoke-RestMethod https://t.divyang.dev/health
# -> @{ ok = True }
```

> If you prefer another subdomain (like `n.divyang.dev`), edit `routes` in `wrangler.toml` (and `hostname` in `infra/variables.tf`) and set the `MUSHAK_POSTHOG_HOST` repository variable in GitHub.

## Configure PostHog Project

In PostHog EU (<https://eu.posthog.com>):
1. Create a project for Mushak (or use a shared **Desktop Apps** project and filter by `app = "mushak"`).
2. In **Project Settings -> Privacy**:
   - Enable **Discard client IP data**.
   - Disable **GeoIP** enrichment (Mushak also sends `$geoip_disable: true` on every event).
3. Copy the project API key (`phc_...`).
4. In GitHub (`divyangchauhan/Mushak` -> **Settings -> Secrets and variables -> Actions**):
   - Secret **`MUSHAK_POSTHOG_TOKEN`** = `phc_...`
   - Optional variable **`MUSHAK_POSTHOG_HOST`** = `https://t.divyang.dev` (already the default).

## Build DAU / WAU / MAU Insights in PostHog

Mushak sends **zero persistent user IDs** — every `app_active` event gets a fresh random UUIDv4 and carries calendar rollover booleans computed locally on the client:

| Metric | Event | Filter | Aggregation | Chart Interval |
| --- | --- | --- | --- | --- |
| **DAU** | `app_active` | *(none, or `daily = true`)* | **Total count** | Day |
| **WAU** | `app_active` | `weekly = true` | **Total count** | Week (Mon–Sun / ISO) |
| **MAU** | `app_active` | `monthly = true` | **Total count** | Month |
| **New installs** | `app_active` | `first_seen = true` | **Total count** | Day / Week / Month |

Break down any of those insights by:
- `channel` (`store`, `msi`, `winget`, `scoop`, `portable`)
- `app_version` (e.g. `0.0.12`)
- `device_model` (e.g. `MX Master 3S`, `Wireless Mouse MX Master 2S`)
- `os` (`win11`, `win10`)
