variable "account_id" {
  description = "Cloudflare Account ID hosting the analytics proxy Worker."
  type        = string
}

variable "zone_name" {
  description = "Root Cloudflare DNS zone name."
  type        = string
  default     = "divyang.dev"
}

variable "hostname" {
  description = "Custom domain bound to the PostHog reverse proxy Worker."
  type        = string
  default     = "t.divyang.dev"
}

variable "script_name" {
  description = "Cloudflare Worker script name (must match wrangler.toml)."
  type        = string
  default     = "divyang-analytics-proxy"
}

variable "compatibility_date" {
  description = "Cloudflare Workers runtime compatibility date."
  type        = string
  default     = "2026-12-01"
}

variable "posthog_api_host" {
  description = "Upstream PostHog ingestion/API host."
  type        = string
  default     = "eu.i.posthog.com"
}

variable "posthog_asset_host" {
  description = "Upstream PostHog static JS assets host."
  type        = string
  default     = "eu-assets.i.posthog.com"
}

variable "strip_client_ip" {
  description = "Strip client IP headers before forwarding to PostHog."
  type        = bool
  default     = true
}
