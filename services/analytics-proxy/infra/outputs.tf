output "endpoint_url" {
  description = "Base HTTPS endpoint to configure as PostHog api_host."
  value       = "https://${cloudflare_workers_custom_domain.analytics_proxy.hostname}"
}

output "health_url" {
  description = "Health check URL for the deployed Worker."
  value       = "https://${cloudflare_workers_custom_domain.analytics_proxy.hostname}/health"
}

output "script_name" {
  description = "Deployed Cloudflare Worker script name."
  value       = cloudflare_workers_script.analytics_proxy.script_name
}

output "zone_id" {
  description = "Resolved Cloudflare Zone ID for zone_name."
  value       = data.cloudflare_zone.primary.id
}
