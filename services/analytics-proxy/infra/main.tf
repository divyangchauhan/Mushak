terraform {
  required_version = ">= 1.8.0"

  required_providers {
    cloudflare = {
      source  = "cloudflare/cloudflare"
      version = "~> 5.0"
    }
  }
}

provider "cloudflare" {
  # Authenticate via CLOUDFLARE_API_TOKEN environment variable.
}

data "cloudflare_zone" "primary" {
  filter = {
    name = var.zone_name
    account = {
      id = var.account_id
    }
  }
}

resource "cloudflare_workers_script" "analytics_proxy" {
  account_id         = var.account_id
  script_name        = var.script_name
  compatibility_date = var.compatibility_date
  main_module        = "worker.js"
  content_file       = "${path.module}/../src/worker.js"
  content_sha256     = filesha256("${path.module}/../src/worker.js")

  bindings = [
    {
      name = "POSTHOG_API_HOST"
      type = "plain_text"
      text = var.posthog_api_host
    },
    {
      name = "POSTHOG_ASSET_HOST"
      type = "plain_text"
      text = var.posthog_asset_host
    },
    {
      name = "STRIP_CLIENT_IP"
      type = "plain_text"
      text = var.strip_client_ip ? "true" : "false"
    },
  ]
}

resource "cloudflare_workers_custom_domain" "analytics_proxy" {
  account_id = var.account_id
  zone_id    = data.cloudflare_zone.primary.id
  zone_name  = var.zone_name
  hostname   = var.hostname
  service    = cloudflare_workers_script.analytics_proxy.script_name
}
