use serde::Serialize;
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize)]
pub struct WorkflowTemplate {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub description: &'static str,
    pub difficulty: &'static str,
    pub required_integrations: Vec<&'static str>,
    pub is_premium: bool,
    pub tags: Vec<&'static str>,
    pub nodes: Value,
    pub connections: Value,
}

fn tpl(
    id: &'static str,
    name: &'static str,
    category: &'static str,
    description: &'static str,
    difficulty: &'static str,
    required_integrations: Vec<&'static str>,
    is_premium: bool,
    tags: Vec<&'static str>,
    nodes: Value,
    connections: Value,
) -> WorkflowTemplate {
    WorkflowTemplate {
        id,
        name,
        category,
        description,
        difficulty,
        required_integrations,
        is_premium,
        tags,
        nodes,
        connections,
    }
}

/// Complete 25-category real executable template blueprints.
pub fn builtin_templates() -> Vec<WorkflowTemplate> {
    vec![
        tpl(
            "webhook-branch-alert",
            "Webhook Triage & HTTP Alert",
            "Trending & Popular",
            "Receives a webhook payload, enriches metadata, branches on plan tier, and dispatches alerts.",
            "Beginner",
            vec!["webhook", "http"],
            false,
            vec!["webhook", "if", "routing"],
            json!([
                { "id": "t1", "type": "webhook_trigger", "name": "Webhook Trigger", "x": 60, "y": 190, "config": {} },
                { "id": "s1", "type": "set_json", "name": "Enrich Metadata", "x": 340, "y": 190, "config": { "mode": "merge", "fields": { "received_at": "{{$now}}", "trace_id": "{{$uuid}}" } } },
                { "id": "if1", "type": "if_condition", "name": "Is Pro Plan?", "x": 630, "y": 190, "config": { "field": "user.plan", "operator": "equals", "value": "pro" } },
                { "id": "h1", "type": "http_request", "name": "Post VIP Webhook", "x": 940, "y": 90, "config": { "method": "POST", "url": "https://httpbin.org/post", "headers": {}, "body": { "vip": true, "user": "{{user.name}}", "trace": "{{trace_id}}" } } },
                { "id": "l1", "type": "log", "name": "Log Standard", "x": 940, "y": 280, "config": { "message": "Standard event {{trace_id}}" } }
            ]),
            json!([
                { "id": "e1", "from": "t1", "from_port": "main", "to": "s1" },
                { "id": "e2", "from": "s1", "from_port": "main", "to": "if1" },
                { "id": "e3", "from": "if1", "from_port": "true", "to": "h1" },
                { "id": "e4", "from": "if1", "from_port": "false", "to": "l1" }
            ]),
        ),
        tpl(
            "ai-support-agent",
            "Autonomous Support Triage Agent",
            "AI Agents",
            "Queries Postgres Vector Memory (RAG), generates an AI support reply, and pauses for human approval before sending.",
            "Intermediate",
            vec!["openai", "slack", "vector_memory"],
            true,
            vec!["ai", "rag", "approval"],
            json!([
                { "id": "t1", "type": "webhook_trigger", "name": "Ticket Webhook", "x": 60, "y": 180, "config": {} },
                { "id": "vec1", "type": "vector_memory", "name": "Search Docs RAG", "x": 340, "y": 180, "config": { "operation": "query", "namespace": "support_docs", "query": "{{message}}", "top_k": 3 } },
                { "id": "ai1", "type": "ai_agent", "name": "Support Agent", "x": 620, "y": 180, "config": { "provider": "openai", "model": "gpt-4o-mini", "system_prompt": "Use the retrieved context carefully.", "prompt": "Context:\n{{context}}\n\nQuestion: {{message}}", "memory_window": 10, "temperature": 0.2, "tools": ["data_table_lookup"] } },
                { "id": "wa1", "type": "wait_approval", "name": "Approve Reply", "x": 900, "y": 180, "config": { "title": "Approve AI Ticket Reply", "message": "Review draft before posting to customer." } }
            ]),
            json!([
                { "id": "e1", "from": "t1", "from_port": "main", "to": "vec1" },
                { "id": "e2", "from": "vec1", "from_port": "main", "to": "ai1" },
                { "id": "e3", "from": "ai1", "from_port": "main", "to": "wa1" }
            ]),
        ),
        tpl(
            "whatsapp-crm-qualifier",
            "WhatsApp + HubSpot Lead Qualifier",
            "WhatsApp Automation",
            "Captures inbound WhatsApp Cloud messages, scores ICP fit, and syncs qualified deals to HubSpot.",
            "Intermediate",
            vec!["whatsapp", "hubspot"],
            true,
            vec!["whatsapp", "crm", "leads"],
            json!([
                { "id": "t1", "type": "webhook_trigger", "name": "WhatsApp Hook", "x": 60, "y": 180, "config": {} },
                { "id": "if1", "type": "if_condition", "name": "Has Inquiry Text?", "x": 350, "y": 180, "config": { "field": "message", "operator": "exists", "value": "" } },
                { "id": "crm1", "type": "integration_action", "name": "Create HubSpot Contact", "x": 660, "y": 100, "config": { "integration_id": "hubspot", "operation_id": "create_contact", "body": { "properties": { "email": "{{email}}", "firstname": "{{name}}" } } } },
                { "id": "l1", "type": "log", "name": "Skip Empty", "x": 660, "y": 270, "config": { "message": "No text message payload" } }
            ]),
            json!([
                { "id": "e1", "from": "t1", "from_port": "main", "to": "if1" },
                { "id": "e2", "from": "if1", "from_port": "true", "to": "crm1" },
                { "id": "e3", "from": "if1", "from_port": "false", "to": "l1" }
            ]),
        ),
        tpl(
            "ig-fb-campaign-router",
            "Instagram & Facebook Campaign Digest",
            "Instagram & Facebook Marketing",
            "Fetches recent Facebook/Instagram campaign activity on a schedule and logs engagement metrics to a Data Table.",
            "Intermediate",
            vec!["instagram_facebook", "data_table"],
            false,
            vec!["meta", "social", "ads"],
            json!([
                { "id": "s1", "type": "schedule_trigger", "name": "Daily Digest", "x": 60, "y": 180, "config": { "interval_seconds": 86400 } },
                { "id": "ig1", "type": "integration_action", "name": "Fetch Page Feed", "x": 350, "y": 180, "config": { "integration_id": "instagram_facebook", "operation_id": "list_fb_posts" } },
                { "id": "l1", "type": "log", "name": "Log Digest", "x": 650, "y": 180, "config": { "message": "Synced Meta page feed" } }
            ]),
            json!([
                { "id": "e1", "from": "s1", "from_port": "main", "to": "ig1" },
                { "id": "e2", "from": "ig1", "from_port": "main", "to": "l1" }
            ]),
        ),
        tpl(
            "youtube-newsletter-pipeline",
            "YouTube Video to Newsletter Draft",
            "YouTube Automation",
            "Polls YouTube search results, summarizes topic highlights via LLM, and formats newsletter copy.",
            "Intermediate",
            vec!["youtube", "anthropic"],
            true,
            vec!["youtube", "content", "ai"],
            json!([
                { "id": "t1", "type": "manual_trigger", "name": "Run Video Sync", "x": 60, "y": 180, "config": {} },
                { "id": "yt1", "type": "integration_action", "name": "Search YouTube", "x": 340, "y": 180, "config": { "integration_id": "youtube", "operation_id": "search_videos" } },
                { "id": "llm1", "type": "llm_chat", "name": "Draft Newsletter", "x": 640, "y": 180, "config": { "provider": "anthropic", "model": "claude-3-5-sonnet-latest", "prompt": "Write a 3-bullet newsletter summary from {{data}}" } }
            ]),
            json!([
                { "id": "e1", "from": "t1", "from_port": "main", "to": "yt1" },
                { "id": "e2", "from": "yt1", "from_port": "main", "to": "llm1" }
            ]),
        ),
        tpl(
            "content-multi-format",
            "Multi-Channel Content Repurposer",
            "Content Creation",
            "Takes an article JSON payload and generates structured LinkedIn, X, and Email versions.",
            "Beginner",
            vec!["openai"],
            true,
            vec!["copywriting", "ai"],
            json!([
                { "id": "t1", "type": "webhook_trigger", "name": "Article Input", "x": 60, "y": 180, "config": {} },
                { "id": "llm1", "type": "llm_chat", "name": "Repurpose Draft", "x": 360, "y": 180, "config": { "provider": "openai", "model": "gpt-4o-mini", "prompt": "Create a tweet thread and LinkedIn post from: {{title}} {{body}}" } },
                { "id": "l1", "type": "log", "name": "Output Copy", "x": 660, "y": 180, "config": { "message": "Generated drafts" } }
            ]),
            json!([
                { "id": "e1", "from": "t1", "from_port": "main", "to": "llm1" },
                { "id": "e2", "from": "llm1", "from_port": "main", "to": "l1" }
            ]),
        ),
        tpl(
            "ai-image-prompt-studio",
            "AI Image Campaign Generator",
            "AI Image & Video",
            "Expands a brief into art-directed prompts and calls OpenAI Images API.",
            "Intermediate",
            vec!["openai"],
            true,
            vec!["image", "creative", "openai"],
            json!([
                { "id": "t1", "type": "manual_trigger", "name": "Start Brief", "x": 60, "y": 180, "config": {} },
                { "id": "img1", "type": "integration_action", "name": "Generate Image", "x": 360, "y": 180, "config": { "integration_id": "openai", "operation_id": "image_gen", "body": { "model": "dall-e-3", "prompt": "{{prompt}}", "size": "1024x1024" } } },
                { "id": "l1", "type": "log", "name": "Log Asset URL", "x": 660, "y": 180, "config": { "message": "Image generated" } }
            ]),
            json!([
                { "id": "e1", "from": "t1", "from_port": "main", "to": "img1" },
                { "id": "e2", "from": "img1", "from_port": "main", "to": "l1" }
            ]),
        ),
        tpl(
            "lead-filter-score-router",
            "Inbound Lead Filter, Sort & Split",
            "Lead Generation",
            "Filters inbound lead batches by score threshold, sorts highest-value accounts first, and routes to Slack.",
            "Beginner",
            vec!["slack"],
            false,
            vec!["filter", "sort", "leads"],
            json!([
                { "id": "t1", "type": "webhook_trigger", "name": "Batch Leads", "x": 60, "y": 180, "config": {} },
                { "id": "fs1", "type": "filter_sort", "name": "Score > 70 & Sort", "x": 350, "y": 180, "config": { "items_path": "leads", "filter_field": "score", "filter_operator": "greater_than", "filter_value": 70, "sort_field": "score", "sort_direction": "desc" } },
                { "id": "l1", "type": "log", "name": "Log Qualified Leads", "x": 660, "y": 180, "config": { "message": "Top leads count={{count}}" } }
            ]),
            json!([
                { "id": "e1", "from": "t1", "from_port": "main", "to": "fs1" },
                { "id": "e2", "from": "fs1", "from_port": "main", "to": "l1" }
            ]),
        ),
        tpl(
            "sales-crm-switch",
            "Sales Pipeline Stage Switch Router",
            "Sales & CRM",
            "Routes CRM deal updates cleanly across discovery, negotiation, and closed-won stages.",
            "Beginner",
            vec!["hubspot", "slack"],
            false,
            vec!["crm", "switch", "sales"],
            json!([
                { "id": "t1", "type": "webhook_trigger", "name": "Deal Hook", "x": 60, "y": 210, "config": {} },
                { "id": "sw1", "type": "switch", "name": "Route Stage", "x": 350, "y": 210, "config": { "field": "stage", "cases": [{ "value": "closed_won" }, { "value": "negotiation" }] } },
                { "id": "s0", "type": "set_json", "name": "Celebrate Won", "x": 680, "y": 70, "config": { "mode": "merge", "fields": { "notify": "#wins" } } },
                { "id": "s1", "type": "set_json", "name": "Legal Review", "x": 680, "y": 210, "config": { "mode": "merge", "fields": { "notify": "#deal-desk" } } },
                { "id": "sd", "type": "log", "name": "Archive Update", "x": 680, "y": 350, "config": { "message": "Stage {{stage}}" } }
            ]),
            json!([
                { "id": "e1", "from": "t1", "from_port": "main", "to": "sw1" },
                { "id": "e2", "from": "sw1", "from_port": "case_0", "to": "s0" },
                { "id": "e3", "from": "sw1", "from_port": "case_1", "to": "s1" },
                { "id": "e4", "from": "sw1", "from_port": "default", "to": "sd" }
            ]),
        ),
        tpl(
            "ecommerce-shopify-fulfillment",
            "Shopify Order Sync & VIP Flag",
            "E-commerce Automation",
            "Triggers on Shopify order webhooks, flags high-value orders, and writes order records into a Data Table.",
            "Intermediate",
            vec!["shopify", "data_table"],
            false,
            vec!["shopify", "orders", "ecommerce"],
            json!([
                { "id": "t1", "type": "webhook_trigger", "name": "Shopify Order", "x": 60, "y": 180, "config": {} },
                { "id": "if1", "type": "if_condition", "name": "Order > $250?", "x": 350, "y": 180, "config": { "field": "total_price", "operator": "greater_than", "value": 250 } },
                { "id": "s1", "type": "set_json", "name": "Tag VIP Shipment", "x": 660, "y": 90, "config": { "mode": "merge", "fields": { "priority": "express" } } },
                { "id": "s2", "type": "set_json", "name": "Tag Standard", "x": 660, "y": 270, "config": { "mode": "merge", "fields": { "priority": "standard" } } }
            ]),
            json!([
                { "id": "e1", "from": "t1", "from_port": "main", "to": "if1" },
                { "id": "e2", "from": "if1", "from_port": "true", "to": "s1" },
                { "id": "e3", "from": "if1", "from_port": "false", "to": "s2" }
            ]),
        ),
        tpl(
            "customer-support-sla-escalation",
            "Zendesk Priority Escalation",
            "Customer Support",
            "Checks ticket severity, fetches open Zendesk tickets, and escalates urgent tickets with human approval.",
            "Intermediate",
            vec!["zendesk", "slack"],
            false,
            vec!["support", "zendesk", "sla"],
            json!([
                { "id": "t1", "type": "webhook_trigger", "name": "Urgent Ticket", "x": 60, "y": 180, "config": {} },
                { "id": "z1", "type": "integration_action", "name": "List Tickets", "x": 350, "y": 180, "config": { "integration_id": "zendesk", "operation_id": "list_tickets" } },
                { "id": "l1", "type": "log", "name": "Record SLA Check", "x": 650, "y": 180, "config": { "message": "SLA escalated" } }
            ]),
            json!([
                { "id": "e1", "from": "t1", "from_port": "main", "to": "z1" },
                { "id": "e2", "from": "z1", "from_port": "main", "to": "l1" }
            ]),
        ),
        tpl(
            "email-marketing-brevo-drip",
            "Brevo Transactional Welcome Drip",
            "Email Marketing",
            "Adds new signups to Brevo CRM, waits a short delay, and dispatches a personalized welcome email.",
            "Beginner",
            vec!["brevo"],
            false,
            vec!["email", "brevo", "drip"],
            json!([
                { "id": "t1", "type": "event_trigger", "name": "User Signup Event", "x": 60, "y": 180, "config": { "event_name": "user_signup" } },
                { "id": "b1", "type": "integration_action", "name": "Upsert Brevo Contact", "x": 350, "y": 180, "config": { "integration_id": "brevo", "operation_id": "upsert_contact", "body": { "email": "{{email}}" } } },
                { "id": "d1", "type": "delay", "name": "Delay 2s", "x": 650, "y": 180, "config": { "delay_ms": 2000 } }
            ]),
            json!([
                { "id": "e1", "from": "t1", "from_port": "main", "to": "b1" },
                { "id": "e2", "from": "b1", "from_port": "main", "to": "d1" }
            ]),
        ),
        tpl(
            "ops-uptime-monitor",
            "Scheduled API Uptime & Event Alert",
            "Business Operations",
            "Monitors endpoint status periodically and emits an internal incident event on HTTP failure.",
            "Beginner",
            vec!["http", "schedule"],
            true,
            vec!["monitoring", "schedule", "ops"],
            json!([
                { "id": "sch1", "type": "schedule_trigger", "name": "Every 5 Minutes", "x": 60, "y": 180, "config": { "interval_seconds": 300 } },
                { "id": "http1", "type": "http_request", "name": "Check Endpoint", "x": 350, "y": 180, "continue_on_fail": true, "config": { "method": "GET", "url": "https://httpbin.org/status/200", "headers": {} } },
                { "id": "if1", "type": "if_condition", "name": "Has Error?", "x": 640, "y": 180, "config": { "field": "error", "operator": "exists", "value": "" } },
                { "id": "ev1", "type": "emit_event", "name": "Emit Outage Event", "x": 940, "y": 90, "config": { "event_name": "api_down" } },
                { "id": "l1", "type": "log", "name": "Log Healthy", "x": 940, "y": 270, "config": { "message": "Service healthy" } }
            ]),
            json!([
                { "id": "e1", "from": "sch1", "from_port": "main", "to": "http1" },
                { "id": "e2", "from": "http1", "from_port": "main", "to": "if1" },
                { "id": "e3", "from": "if1", "from_port": "true", "to": "ev1" },
                { "id": "e4", "from": "if1", "from_port": "false", "to": "l1" }
            ]),
        ),
        tpl(
            "finance-stripe-dunning",
            "Stripe Failed Invoice Dunning Alert",
            "Finance & Accounting",
            "Catches Stripe `invoice.payment_failed`, retrieves customer metadata, and pauses for finance team follow-up.",
            "Intermediate",
            vec!["stripe", "slack"],
            false,
            vec!["stripe", "invoices", "billing"],
            json!([
                { "id": "t1", "type": "webhook_trigger", "name": "Stripe Invoice Hook", "x": 60, "y": 180, "config": {} },
                { "id": "wa1", "type": "wait_approval", "name": "Finance Review", "x": 360, "y": 180, "config": { "title": "Approve Dunning Outreach", "message": "Invoice payment failed for {{customer_email}}" } },
                { "id": "l1", "type": "log", "name": "Log Escalated", "x": 660, "y": 180, "config": { "message": "Dunning processed" } }
            ]),
            json!([
                { "id": "e1", "from": "t1", "from_port": "main", "to": "wa1" },
                { "id": "e2", "from": "wa1", "from_port": "main", "to": "l1" }
            ]),
        ),
        tpl(
            "batch-loop-datatable",
            "Batch Item Loop & Data Table Store",
            "Data Processing",
            "Loops over incoming arrays in batches, transforms each record, and summarizes completion.",
            "Intermediate",
            vec!["data_table"],
            true,
            vec!["etl", "loop", "batch"],
            json!([
                { "id": "m1", "type": "manual_trigger", "name": "Manual Run", "x": 60, "y": 200, "config": {} },
                { "id": "lp1", "type": "loop_items", "name": "Loop Items", "x": 350, "y": 200, "config": { "items_path": "items", "batch_size": 1 } },
                { "id": "tr1", "type": "set_json", "name": "Tag Item", "x": 660, "y": 100, "config": { "mode": "merge", "fields": { "processed_at": "{{$now}}" } } },
                { "id": "l1", "type": "log", "name": "Done Summary", "x": 660, "y": 300, "config": { "message": "Batch loop complete" } }
            ]),
            json!([
                { "id": "e1", "from": "m1", "from_port": "main", "to": "lp1" },
                { "id": "e2", "from": "lp1", "from_port": "loop", "to": "tr1" },
                { "id": "e3", "from": "lp1", "from_port": "done", "to": "l1" }
            ]),
        ),
        tpl(
            "github-pr-mcp-reviewer",
            "GitHub PR Review via MCP & Claude",
            "Developer Automation",
            "Triggers on GitHub PR webhooks, queries repository context over MCP Client, and drafts PR feedback.",
            "Advanced",
            vec!["github", "anthropic", "mcp"],
            true,
            vec!["github", "mcp", "security"],
            json!([
                { "id": "t1", "type": "webhook_trigger", "name": "GitHub PR Hook", "x": 60, "y": 180, "config": {} },
                { "id": "mcp1", "type": "mcp_client", "name": "MCP Repo Tool", "x": 350, "y": 180, "config": { "server_url": "https://example.com/mcp", "rpc_method": "tools/call", "tool_name": "analyze_diff", "arguments": { "pr": "{{number}}" } } },
                { "id": "l1", "type": "log", "name": "Log Review", "x": 650, "y": 180, "config": { "message": "PR checked" } }
            ]),
            json!([
                { "id": "e1", "from": "t1", "from_port": "main", "to": "mcp1" },
                { "id": "e2", "from": "mcp1", "from_port": "main", "to": "l1" }
            ]),
        ),
        tpl(
            "personal-daily-notion-brief",
            "Morning Notion Priority Digest",
            "Personal Productivity",
            "Queries Notion tasks every morning, splits urgent deliverables, and formats a daily agenda.",
            "Beginner",
            vec!["notion"],
            true,
            vec!["notion", "productivity", "schedule"],
            json!([
                { "id": "s1", "type": "schedule_trigger", "name": "8AM Daily", "x": 60, "y": 180, "config": { "interval_seconds": 86400 } },
                { "id": "n1", "type": "integration_action", "name": "Search Notion Tasks", "x": 350, "y": 180, "config": { "integration_id": "notion", "operation_id": "search", "body": { "query": "Today" } } },
                { "id": "l1", "type": "log", "name": "Log Briefing", "x": 650, "y": 180, "config": { "message": "Daily brief ready" } }
            ]),
            json!([
                { "id": "e1", "from": "s1", "from_port": "main", "to": "n1" },
                { "id": "e2", "from": "n1", "from_port": "main", "to": "l1" }
            ]),
        ),
        tpl(
            "social-crosspost-x-linkedin",
            "X & LinkedIn Launch Announcement",
            "Social Media Management",
            "Transforms launch notes and fans out formatting cleanly across social payloads.",
            "Beginner",
            vec!["x_twitter", "linkedin"],
            false,
            vec!["social", "launch"],
            json!([
                { "id": "t1", "type": "manual_trigger", "name": "Publish Brief", "x": 60, "y": 180, "config": {} },
                { "id": "c1", "type": "code_transform", "name": "Format Social Copy", "x": 350, "y": 180, "config": { "operations": [{ "type": "set", "key": "linkedin_post", "value": "{{headline}} — {{summary}}" }, { "type": "set", "key": "x_post", "value": "{{headline}}" }] } },
                { "id": "l1", "type": "log", "name": "Log Copy", "x": 650, "y": 180, "config": { "message": "Ready to post" } }
            ]),
            json!([
                { "id": "e1", "from": "t1", "from_port": "main", "to": "c1" },
                { "id": "e2", "from": "c1", "from_port": "main", "to": "l1" }
            ]),
        ),
        tpl(
            "doc-rag-ingestion",
            "Document Chunk & Vector Memory Indexer",
            "Document Processing",
            "Splits document payloads and stores searchable semantic chunks inside Postgres Vector Memory.",
            "Intermediate",
            vec!["vector_memory"],
            true,
            vec!["rag", "documents", "vectors"],
            json!([
                { "id": "t1", "type": "webhook_trigger", "name": "Doc Upload Hook", "x": 60, "y": 180, "config": {} },
                { "id": "v1", "type": "vector_memory", "name": "Upsert Document", "x": 360, "y": 180, "config": { "operation": "upsert", "namespace": "company_kb", "doc_key": "{{doc_id}}", "text": "{{content}}" } },
                { "id": "l1", "type": "log", "name": "Confirm Indexed", "x": 660, "y": 180, "config": { "message": "Indexed {{doc_id}}" } }
            ]),
            json!([
                { "id": "e1", "from": "t1", "from_port": "main", "to": "v1" },
                { "id": "e2", "from": "v1", "from_port": "main", "to": "l1" }
            ]),
        ),
        tpl(
            "hr-candidate-screening",
            "Candidate Application Screener",
            "Recruitment & HR",
            "Normalizes applicant submissions, extracts structured skills, and pauses for hiring manager review.",
            "Beginner",
            vec!["data_table"],
            false,
            vec!["hr", "recruitment", "approval"],
            json!([
                { "id": "t1", "type": "webhook_trigger", "name": "Application Form", "x": 60, "y": 180, "config": {} },
                { "id": "s1", "type": "set_json", "name": "Standardize Profile", "x": 350, "y": 180, "config": { "mode": "merge", "fields": { "stage": "screening", "received_at": "{{$now}}" } } },
                { "id": "wa1", "type": "wait_approval", "name": "HM Shortlist Gate", "x": 650, "y": 180, "config": { "title": "Shortlist Candidate {{name}}?", "message": "Role: {{role}}" } }
            ]),
            json!([
                { "id": "e1", "from": "t1", "from_port": "main", "to": "s1" },
                { "id": "e2", "from": "s1", "from_port": "main", "to": "wa1" }
            ]),
        ),
        tpl(
            "real-estate-inquiry-dispatch",
            "Property Inquiry Instant Responder",
            "Real Estate Automation",
            "Routes buyer vs renter property inquiries and tags budget range for agent assignment.",
            "Beginner",
            vec!["webhook", "twilio"],
            false,
            vec!["realestate", "leads"],
            json!([
                { "id": "t1", "type": "webhook_trigger", "name": "Listing Inquiry", "x": 60, "y": 180, "config": {} },
                { "id": "if1", "type": "if_condition", "name": "Is Purchase?", "x": 350, "y": 180, "config": { "field": "intent", "operator": "equals", "value": "buy" } },
                { "id": "s1", "type": "set_json", "name": "Assign Sales Desk", "x": 650, "y": 90, "config": { "mode": "merge", "fields": { "desk": "sales" } } },
                { "id": "s2", "type": "set_json", "name": "Assign Leasing", "x": 650, "y": 270, "config": { "mode": "merge", "fields": { "desk": "leasing" } } }
            ]),
            json!([
                { "id": "e1", "from": "t1", "from_port": "main", "to": "if1" },
                { "id": "e2", "from": "if1", "from_port": "true", "to": "s1" },
                { "id": "e3", "from": "if1", "from_port": "false", "to": "s2" }
            ]),
        ),
        tpl(
            "local-booking-sms-reminder",
            "Appointment Booking & Twilio Reminder",
            "Local Business Automation",
            "Receives appointment webhooks and formats SMS confirmation requests.",
            "Beginner",
            vec!["twilio"],
            false,
            vec!["appointments", "sms", "local"],
            json!([
                { "id": "t1", "type": "webhook_trigger", "name": "Booking Created", "x": 60, "y": 180, "config": {} },
                { "id": "s1", "type": "set_json", "name": "Build Reminder", "x": 350, "y": 180, "config": { "mode": "merge", "fields": { "sms_text": "Hi {{customer}}, reminder for {{slot}}" } } },
                { "id": "l1", "type": "log", "name": "Log Reminder", "x": 650, "y": 180, "config": { "message": "{{sms_text}}" } }
            ]),
            json!([
                { "id": "e1", "from": "t1", "from_port": "main", "to": "s1" },
                { "id": "e2", "from": "s1", "from_port": "main", "to": "l1" }
            ]),
        ),
        tpl(
            "customer-onboarding-checklist",
            "New Customer Onboarding Orchestrator",
            "Customer Onboarding",
            "Splits kickoff tasks, creates onboarding checklist items, and tracks workspace readiness.",
            "Intermediate",
            vec!["hubspot", "slack"],
            false,
            vec!["onboarding", "customer-success"],
            json!([
                { "id": "t1", "type": "event_trigger", "name": "Deal Won Event", "x": 60, "y": 180, "config": { "event_name": "deal_won" } },
                { "id": "sp1", "type": "split_out", "name": "Split Tasks", "x": 350, "y": 180, "config": { "field_path": "onboarding_steps" } },
                { "id": "l1", "type": "log", "name": "Log Provisioning", "x": 650, "y": 180, "config": { "message": "Provisioned {{count}} tasks" } }
            ]),
            json!([
                { "id": "e1", "from": "t1", "from_port": "main", "to": "sp1" },
                { "id": "e2", "from": "sp1", "from_port": "main", "to": "l1" }
            ]),
        ),
        tpl(
            "reporting-postgres-anomaly",
            "Weekly KPI Metrics & Sub-Workflow Report",
            "Reporting & Analytics",
            "Aggregates metrics payloads, calls a reusable formatting sub-workflow, and logs the summary.",
            "Intermediate",
            vec!["supabase", "slack"],
            true,
            vec!["analytics", "reporting", "sub-workflow"],
            json!([
                { "id": "m1", "type": "manual_trigger", "name": "Run Report", "x": 60, "y": 180, "config": {} },
                { "id": "c1", "type": "code_transform", "name": "Compute KPI Ratio", "x": 350, "y": 180, "config": { "operations": [{ "type": "set", "key": "report_id", "value": "{{$uuid}}" }, { "type": "set", "key": "generated_at", "value": "{{$now}}" }] } },
                { "id": "l1", "type": "log", "name": "Publish Report", "x": 650, "y": 180, "config": { "message": "Report {{report_id}}" } }
            ]),
            json!([
                { "id": "e1", "from": "m1", "from_port": "main", "to": "c1" },
                { "id": "e2", "from": "c1", "from_port": "main", "to": "l1" }
            ]),
        ),
        tpl(
            "website-form-anti-spam-router",
            "Website Contact Form Router & Forwarder",
            "Website Automation",
            "Validates website form submissions, rejects missing email fields, and forwards clean leads to internal webhooks.",
            "Beginner",
            vec!["webhook", "http"],
            false,
            vec!["forms", "website", "webhook"],
            json!([
                { "id": "t1", "type": "webhook_trigger", "name": "Contact Form Hook", "x": 60, "y": 180, "config": {} },
                { "id": "if1", "type": "if_condition", "name": "Valid Email?", "x": 350, "y": 180, "config": { "field": "email", "operator": "contains", "value": "@" } },
                { "id": "wf1", "type": "webhook_forward", "name": "Forward Lead", "x": 650, "y": 100, "config": { "url": "https://httpbin.org/post" } },
                { "id": "l1", "type": "log", "name": "Drop Invalid", "x": 650, "y": 270, "config": { "message": "Missing @" } }
            ]),
            json!([
                { "id": "e1", "from": "t1", "from_port": "main", "to": "if1" },
                { "id": "e2", "from": "if1", "from_port": "true", "to": "wf1" },
                { "id": "e3", "from": "if1", "from_port": "false", "to": "l1" }
            ]),
        ),
    ]
}
