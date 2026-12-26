use std::collections::HashMap;
use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize)]
pub struct IntegrationOperationDef {
    pub id: &'static str,
    pub label: &'static str,
    pub op_kind: &'static str, // "action" | "search" | "create" | "read" | "update" | "delete" | "trigger"
    pub method: &'static str,
    pub path: &'static str,
    pub description: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct IntegrationCatalogEntry {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub icon: &'static str,
    pub base_url: &'static str,
    pub auth_methods: &'static [&'static str],
    pub auth_header_prefix: &'static str,
    pub test_path: Option<&'static str>,
    pub compatibility_status: &'static str, // "configurable_rest" | "requires_live_oauth"
    pub rate_limit_hint: &'static str,
    pub docs_url: &'static str,
    pub operations: Vec<IntegrationOperationDef>,
}

fn op(
    id: &'static str,
    label: &'static str,
    op_kind: &'static str,
    method: &'static str,
    path: &'static str,
    description: &'static str,
) -> IntegrationOperationDef {
    IntegrationOperationDef {
        id,
        label,
        op_kind,
        method,
        path,
        description,
    }
}

/// Complete categorized Integration Marketplace & Compatibility Register.
/// All connectors expose honest REST templates & credential schemas; external SaaS endpoints
/// remain marked `configurable_rest` or `requires_live_oauth` until tested with live credentials.
pub fn integration_catalog() -> Vec<IntegrationCatalogEntry> {
    vec![
        // --- Communication ---
        IntegrationCatalogEntry {
            id: "slack",
            name: "Slack",
            category: "Communication",
            icon: "forum",
            base_url: "https://slack.com/api",
            auth_methods: &["bearer", "oauth2"],
            auth_header_prefix: "Bearer ",
            test_path: Some("/auth.test"),
            compatibility_status: "configurable_rest",
            rate_limit_hint: "Tiered 1–100 req/min",
            docs_url: "https://api.slack.com/methods",
            operations: vec![
                op("post_message", "Send Channel Message", "create", "POST", "/chat.postMessage", "Post formatted text or Block Kit JSON to a channel"),
                op("list_channels", "List Channels", "search", "GET", "/conversations.list", "List public/private workspace channels"),
                op("update_message", "Update Message", "update", "POST", "/chat.update", "Edit an existing Slack message by ts"),
                op("webhook_trigger", "Webhook / Events API", "trigger", "POST", "/events", "Receive Slack Event Subscriptions via RustFlow webhook"),
            ],
        },
        IntegrationCatalogEntry {
            id: "discord",
            name: "Discord",
            category: "Communication",
            icon: "headset_mic",
            base_url: "https://discord.com/api/v10",
            auth_methods: &["bot_token", "webhook"],
            auth_header_prefix: "Bot ",
            test_path: Some("/users/@me"),
            compatibility_status: "configurable_rest",
            rate_limit_hint: "50 req/sec global + route buckets",
            docs_url: "https://discord.com/developers/docs",
            operations: vec![
                op("send_channel_msg", "Send Channel Message", "create", "POST", "/channels/{{channel_id}}/messages", "Send message or embeds to a Discord channel"),
                op("get_channel", "Get Channel", "read", "GET", "/channels/{{channel_id}}", "Read Discord channel metadata"),
            ],
        },
        IntegrationCatalogEntry {
            id: "telegram",
            name: "Telegram",
            category: "Communication",
            icon: "send",
            base_url: "https://api.telegram.org",
            auth_methods: &["bot_token"],
            auth_header_prefix: "",
            test_path: None,
            compatibility_status: "configurable_rest",
            rate_limit_hint: "30 msg/sec across chats",
            docs_url: "https://core.telegram.org/bots/api",
            operations: vec![
                op("send_message", "Send Message", "create", "POST", "/bot{{bot_token}}/sendMessage", "Send Markdown/HTML Telegram message"),
                op("get_updates", "Poll Updates", "read", "GET", "/bot{{bot_token}}/getUpdates", "Fetch recent bot updates"),
            ],
        },
        IntegrationCatalogEntry {
            id: "whatsapp",
            name: "WhatsApp Cloud",
            category: "Communication",
            icon: "chat",
            base_url: "https://graph.facebook.com/v20.0",
            auth_methods: &["bearer", "oauth2"],
            auth_header_prefix: "Bearer ",
            test_path: None,
            compatibility_status: "requires_live_oauth",
            rate_limit_hint: "Meta Cloud tier limits",
            docs_url: "https://developers.facebook.com/docs/whatsapp/cloud-api",
            operations: vec![
                op("send_text", "Send WhatsApp Message", "create", "POST", "/{{phone_number_id}}/messages", "Send template or session message via WhatsApp Cloud API"),
                op("upload_media", "Upload Media", "create", "POST", "/{{phone_number_id}}/media", "Register media attachment"),
            ],
        },
        IntegrationCatalogEntry {
            id: "twilio",
            name: "Twilio",
            category: "Communication",
            icon: "sms",
            base_url: "https://api.twilio.com/2010-04-01",
            auth_methods: &["basic"],
            auth_header_prefix: "Basic ",
            test_path: None,
            compatibility_status: "configurable_rest",
            rate_limit_hint: "100 MPS default",
            docs_url: "https://www.twilio.com/docs/usage/api",
            operations: vec![
                op("send_sms", "Send SMS / WhatsApp", "create", "POST", "/Accounts/{{account_sid}}/Messages.json", "Send SMS via Twilio REST API"),
                op("list_messages", "List Messages", "search", "GET", "/Accounts/{{account_sid}}/Messages.json", "Query message logs"),
            ],
        },
        IntegrationCatalogEntry {
            id: "microsoft_teams",
            name: "Microsoft Teams",
            category: "Communication",
            icon: "groups",
            base_url: "https://graph.microsoft.com/v1.0",
            auth_methods: &["oauth2"],
            auth_header_prefix: "Bearer ",
            test_path: Some("/me"),
            compatibility_status: "requires_live_oauth",
            rate_limit_hint: "Microsoft Graph limits",
            docs_url: "https://learn.microsoft.com/en-us/graph/teams-concept-overview",
            operations: vec![
                op("send_chat_msg", "Send Channel Message", "create", "POST", "/teams/{{team_id}}/channels/{{channel_id}}/messages", "Post message card to Teams channel"),
                op("list_teams", "List Joined Teams", "search", "GET", "/me/joinedTeams", "List Microsoft Teams"),
            ],
        },
        IntegrationCatalogEntry {
            id: "gmail",
            name: "Gmail",
            category: "Google Workspace",
            icon: "mail",
            base_url: "https://gmail.googleapis.com/gmail/v1",
            auth_methods: &["oauth2"],
            auth_header_prefix: "Bearer ",
            test_path: Some("/users/me/profile"),
            compatibility_status: "requires_live_oauth",
            rate_limit_hint: "250 quota units/sec/user",
            docs_url: "https://developers.google.com/gmail/api",
            operations: vec![
                op("send_email", "Send Email", "create", "POST", "/users/me/messages/send", "Send base64url MIME email via Gmail API"),
                op("list_messages", "Search Messages", "search", "GET", "/users/me/messages", "Search inbox threads"),
            ],
        },
        IntegrationCatalogEntry {
            id: "google_sheets",
            name: "Google Sheets",
            category: "Google Workspace",
            icon: "table_view",
            base_url: "https://sheets.googleapis.com/v4",
            auth_methods: &["oauth2", "api_key"],
            auth_header_prefix: "Bearer ",
            test_path: None,
            compatibility_status: "requires_live_oauth",
            rate_limit_hint: "60 req/min/user",
            docs_url: "https://developers.google.com/sheets/api",
            operations: vec![
                op("read_range", "Read Sheet Range", "read", "GET", "/spreadsheets/{{spreadsheet_id}}/values/{{range}}", "Read cells in A1 notation"),
                op("append_row", "Append Rows", "create", "POST", "/spreadsheets/{{spreadsheet_id}}/values/{{range}}:append?valueInputOption=USER_ENTERED", "Append rows to sheet"),
                op("update_range", "Update Range", "update", "PUT", "/spreadsheets/{{spreadsheet_id}}/values/{{range}}?valueInputOption=USER_ENTERED", "Overwrite cell range"),
            ],
        },
        IntegrationCatalogEntry {
            id: "google_drive",
            name: "Google Drive",
            category: "Google Workspace",
            icon: "cloud_queue",
            base_url: "https://www.googleapis.com/drive/v3",
            auth_methods: &["oauth2"],
            auth_header_prefix: "Bearer ",
            test_path: Some("/about?fields=user"),
            compatibility_status: "requires_live_oauth",
            rate_limit_hint: "12,000 req/min",
            docs_url: "https://developers.google.com/drive/api",
            operations: vec![
                op("list_files", "Search Files", "search", "GET", "/files", "Search Drive files by query"),
                op("create_file", "Create Metadata File", "create", "POST", "/files", "Create folder or file record"),
                op("delete_file", "Delete File", "delete", "DELETE", "/files/{{file_id}}", "Trash or delete Drive file"),
            ],
        },
        IntegrationCatalogEntry {
            id: "google_calendar",
            name: "Google Calendar",
            category: "Google Workspace",
            icon: "calendar_month",
            base_url: "https://www.googleapis.com/calendar/v3",
            auth_methods: &["oauth2"],
            auth_header_prefix: "Bearer ",
            test_path: Some("/users/me/calendarList"),
            compatibility_status: "requires_live_oauth",
            rate_limit_hint: "Calendar API quota",
            docs_url: "https://developers.google.com/calendar/api",
            operations: vec![
                op("list_events", "List Events", "search", "GET", "/calendars/{{calendar_id}}/events", "List calendar events"),
                op("create_event", "Create Event", "create", "POST", "/calendars/{{calendar_id}}/events", "Schedule calendar event"),
            ],
        },
        IntegrationCatalogEntry {
            id: "youtube",
            name: "YouTube",
            category: "Google Workspace",
            icon: "smart_display",
            base_url: "https://www.googleapis.com/youtube/v3",
            auth_methods: &["oauth2", "api_key"],
            auth_header_prefix: "Bearer ",
            test_path: None,
            compatibility_status: "configurable_rest",
            rate_limit_hint: "10,000 units/day default",
            docs_url: "https://developers.google.com/youtube/v3",
            operations: vec![
                op("search_videos", "Search Videos", "search", "GET", "/search?part=snippet", "Search YouTube channels and videos"),
                op("list_comments", "List Comments", "read", "GET", "/commentThreads?part=snippet", "Fetch video comments"),
            ],
        },
        // --- Microsoft ---
        IntegrationCatalogEntry {
            id: "microsoft_outlook",
            name: "Outlook & Excel (Graph)",
            category: "Microsoft",
            icon: "mark_email_read",
            base_url: "https://graph.microsoft.com/v1.0",
            auth_methods: &["oauth2"],
            auth_header_prefix: "Bearer ",
            test_path: Some("/me"),
            compatibility_status: "requires_live_oauth",
            rate_limit_hint: "Microsoft Graph limits",
            docs_url: "https://learn.microsoft.com/en-us/graph/overview",
            operations: vec![
                op("send_mail", "Send Outlook Mail", "create", "POST", "/me/sendMail", "Send mail via Microsoft Graph"),
                op("list_drive", "List OneDrive / SharePoint", "search", "GET", "/me/drive/root/children", "Browse OneDrive files"),
                op("excel_rows", "Read Excel Table Rows", "read", "GET", "/me/drive/items/{{item_id}}/workbook/tables/{{table}}/rows", "Read Excel workbook rows"),
            ],
        },
        // --- Social Media ---
        IntegrationCatalogEntry {
            id: "instagram_facebook",
            name: "Meta (Instagram & Facebook)",
            category: "Social Media",
            icon: "campaign",
            base_url: "https://graph.facebook.com/v20.0",
            auth_methods: &["oauth2"],
            auth_header_prefix: "Bearer ",
            test_path: Some("/me"),
            compatibility_status: "requires_live_oauth",
            rate_limit_hint: "200 calls/user/hour",
            docs_url: "https://developers.facebook.com/docs/instagram-platform",
            operations: vec![
                op("publish_ig", "Publish IG Container", "create", "POST", "/{{ig_user_id}}/media_publish", "Publish staged Instagram post"),
                op("list_fb_posts", "List Page Feed", "read", "GET", "/{{page_id}}/feed", "Read Facebook page posts"),
            ],
        },
        IntegrationCatalogEntry {
            id: "x_twitter",
            name: "X (Twitter)",
            category: "Social Media",
            icon: "alternate_email",
            base_url: "https://api.x.com/2",
            auth_methods: &["oauth2", "bearer"],
            auth_header_prefix: "Bearer ",
            test_path: Some("/users/me"),
            compatibility_status: "requires_live_oauth",
            rate_limit_hint: "X API v2 app tier",
            docs_url: "https://developer.x.com/en/docs/twitter-api",
            operations: vec![
                op("create_post", "Create Post", "create", "POST", "/tweets", "Publish a post via X API v2"),
                op("search_recent", "Search Recent Posts", "search", "GET", "/tweets/search/recent", "Query recent posts"),
            ],
        },
        IntegrationCatalogEntry {
            id: "linkedin",
            name: "LinkedIn",
            category: "Social Media",
            icon: "badge",
            base_url: "https://api.linkedin.com/v2",
            auth_methods: &["oauth2"],
            auth_header_prefix: "Bearer ",
            test_path: Some("/userinfo"),
            compatibility_status: "requires_live_oauth",
            rate_limit_hint: "LinkedIn Partner limits",
            docs_url: "https://learn.microsoft.com/en-us/linkedin/",
            operations: vec![
                op("create_ugc", "Publish Post", "create", "POST", "/ugcPosts", "Share post on LinkedIn"),
            ],
        },
        IntegrationCatalogEntry {
            id: "reddit",
            name: "Reddit",
            category: "Social Media",
            icon: "forum",
            base_url: "https://oauth.reddit.com",
            auth_methods: &["oauth2", "bearer"],
            auth_header_prefix: "Bearer ",
            test_path: Some("/api/v1/me"),
            compatibility_status: "configurable_rest",
            rate_limit_hint: "100 queries/min OAuth",
            docs_url: "https://www.reddit.com/dev/api/",
            operations: vec![
                op("list_hot", "Read Subreddit Hot", "search", "GET", "/r/{{subreddit}}/hot.json", "Fetch top posts in subreddit"),
            ],
        },
        // --- AI Platforms & Infrastructure ---
        IntegrationCatalogEntry {
            id: "openai",
            name: "OpenAI",
            category: "AI Platforms",
            icon: "smart_toy",
            base_url: "https://api.openai.com/v1",
            auth_methods: &["bearer"],
            auth_header_prefix: "Bearer ",
            test_path: Some("/models"),
            compatibility_status: "configurable_rest",
            rate_limit_hint: "Org RPM/TPM tier",
            docs_url: "https://platform.openai.com/docs/api-reference",
            operations: vec![
                op("chat", "Chat Completions", "action", "POST", "/chat/completions", "Run GPT chat or tool-calling inference"),
                op("embeddings", "Create Embeddings", "action", "POST", "/embeddings", "Generate text-embedding-3 vectors"),
                op("image_gen", "Generate Image", "create", "POST", "/images/generations", "Generate image via DALL-E / gpt-image-1"),
            ],
        },
        IntegrationCatalogEntry {
            id: "anthropic",
            name: "Anthropic Claude",
            category: "AI Platforms",
            icon: "psychology",
            base_url: "https://api.anthropic.com/v1",
            auth_methods: &["x-api-key"],
            auth_header_prefix: "",
            test_path: Some("/models"),
            compatibility_status: "configurable_rest",
            rate_limit_hint: "Tier RPM/ITPM",
            docs_url: "https://docs.anthropic.com/en/api/getting-started",
            operations: vec![
                op("messages", "Messages Inference", "action", "POST", "/messages", "Generate Claude response with tools"),
            ],
        },
        IntegrationCatalogEntry {
            id: "google_gemini",
            name: "Google Gemini",
            category: "AI Platforms",
            icon: "auto_awesome",
            base_url: "https://generativelanguage.googleapis.com/v1beta",
            auth_methods: &["api_key"],
            auth_header_prefix: "",
            test_path: Some("/models"),
            compatibility_status: "configurable_rest",
            rate_limit_hint: "Gemini API quota",
            docs_url: "https://ai.google.dev/api",
            operations: vec![
                op("generate_content", "Generate Content", "action", "POST", "/models/{{model}}:generateContent", "Multimodal/text completion"),
            ],
        },
        IntegrationCatalogEntry {
            id: "ollama_litellm",
            name: "Ollama / LM Studio / LiteLLM",
            category: "AI Infrastructure",
            icon: "memory",
            base_url: "http://localhost:11434/v1",
            auth_methods: &["bearer", "none"],
            auth_header_prefix: "Bearer ",
            test_path: Some("/models"),
            compatibility_status: "configurable_rest",
            rate_limit_hint: "Self-hosted hardware bound",
            docs_url: "https://github.com/ollama/ollama/blob/main/docs/api.md",
            operations: vec![
                op("chat", "OpenAI-Compatible Chat", "action", "POST", "/chat/completions", "Invoke local or LiteLLM proxy model"),
                op("embeddings", "Local Embeddings", "action", "POST", "/embeddings", "Compute local embeddings"),
            ],
        },
        // --- Databases ---
        IntegrationCatalogEntry {
            id: "supabase",
            name: "Supabase",
            category: "Databases",
            icon: "database",
            base_url: "https://{{project_ref}}.supabase.co",
            auth_methods: &["api_key", "bearer"],
            auth_header_prefix: "Bearer ",
            test_path: Some("/rest/v1/"),
            compatibility_status: "configurable_rest",
            rate_limit_hint: "PostgREST + plan limits",
            docs_url: "https://supabase.com/docs/guides/api",
            operations: vec![
                op("select_rows", "Query Table", "search", "GET", "/rest/v1/{{table}}?select=*", "Read rows via Supabase PostgREST"),
                op("insert_row", "Insert Row", "create", "POST", "/rest/v1/{{table}}", "Insert JSON row into table"),
                op("delete_row", "Delete Row", "delete", "DELETE", "/rest/v1/{{table}}?id=eq.{{id}}", "Delete row by ID"),
            ],
        },
        IntegrationCatalogEntry {
            id: "airtable",
            name: "Airtable",
            category: "Databases",
            icon: "grid_on",
            base_url: "https://api.airtable.com/v0",
            auth_methods: &["bearer", "oauth2"],
            auth_header_prefix: "Bearer ",
            test_path: Some("/meta/whoami"),
            compatibility_status: "configurable_rest",
            rate_limit_hint: "5 req/sec/base",
            docs_url: "https://airtable.com/developers/web/api/introduction",
            operations: vec![
                op("list_records", "List Records", "search", "GET", "/{{base_id}}/{{table_id}}", "List records in Airtable base"),
                op("create_records", "Create Records", "create", "POST", "/{{base_id}}/{{table_id}}", "Create Airtable records"),
                op("update_record", "Update Record", "update", "PATCH", "/{{base_id}}/{{table_id}}/{{record_id}}", "Update record fields"),
            ],
        },
        // --- CRM ---
        IntegrationCatalogEntry {
            id: "hubspot",
            name: "HubSpot",
            category: "CRM",
            icon: "hub",
            base_url: "https://api.hubapi.com",
            auth_methods: &["bearer", "oauth2"],
            auth_header_prefix: "Bearer ",
            test_path: Some("/crm/v3/objects/contacts?limit=1"),
            compatibility_status: "configurable_rest",
            rate_limit_hint: "100 req/10sec Private App",
            docs_url: "https://developers.hubspot.com/docs/api/overview",
            operations: vec![
                op("search_contacts", "Search Contacts", "search", "POST", "/crm/v3/objects/contacts/search", "Filter contacts by CRM criteria"),
                op("create_contact", "Create Contact", "create", "POST", "/crm/v3/objects/contacts", "Create HubSpot contact"),
                op("create_deal", "Create Deal", "create", "POST", "/crm/v3/objects/deals", "Create deal in pipeline"),
            ],
        },
        IntegrationCatalogEntry {
            id: "salesforce",
            name: "Salesforce",
            category: "CRM",
            icon: "cloud_done",
            base_url: "https://{{instance}}.salesforce.com/services/data/v60.0",
            auth_methods: &["oauth2"],
            auth_header_prefix: "Bearer ",
            test_path: Some("/sobjects/"),
            compatibility_status: "requires_live_oauth",
            rate_limit_hint: "Org daily API limits",
            docs_url: "https://developer.salesforce.com/docs/apis",
            operations: vec![
                op("soql_query", "SOQL Query", "search", "GET", "/query?q={{soql}}", "Run SOQL query across Salesforce objects"),
                op("create_record", "Create SObject", "create", "POST", "/sobjects/{{sobject}}", "Insert Lead/Account/Contact"),
            ],
        },
        // --- Payments & E-Commerce ---
        IntegrationCatalogEntry {
            id: "stripe",
            name: "Stripe",
            category: "Payments",
            icon: "payments",
            base_url: "https://api.stripe.com/v1",
            auth_methods: &["bearer"],
            auth_header_prefix: "Bearer ",
            test_path: Some("/balance"),
            compatibility_status: "configurable_rest",
            rate_limit_hint: "100 read/write req/sec",
            docs_url: "https://docs.stripe.com/api",
            operations: vec![
                op("list_customers", "List Customers", "search", "GET", "/customers", "Fetch Stripe customer list"),
                op("list_invoices", "List Invoices", "search", "GET", "/invoices", "Read billing invoices"),
                op("get_payment_intent", "Get Payment Intent", "read", "GET", "/payment_intents/{{pi_id}}", "Inspect payment intent status"),
            ],
        },
        IntegrationCatalogEntry {
            id: "razorpay",
            name: "Razorpay",
            category: "Payments",
            icon: "currency_rupee",
            base_url: "https://api.razorpay.com/v1",
            auth_methods: &["basic"],
            auth_header_prefix: "Basic ",
            test_path: Some("/payments?count=1"),
            compatibility_status: "configurable_rest",
            rate_limit_hint: "Razorpay API tier",
            docs_url: "https://razorpay.com/docs/api/",
            operations: vec![
                op("create_order", "Create Payment Order", "create", "POST", "/orders", "Create INR/multi-currency Razorpay order"),
                op("create_payment_link", "Create Payment Link", "create", "POST", "/payment_links", "Generate shareable checkout link"),
                op("fetch_payment", "Fetch Payment", "read", "GET", "/payments/{{payment_id}}", "Inspect captured payment"),
            ],
        },
        IntegrationCatalogEntry {
            id: "shopify",
            name: "Shopify",
            category: "E-commerce",
            icon: "shopping_bag",
            base_url: "https://{{store}}.myshopify.com/admin/api/2024-10",
            auth_methods: &["x-shopify-access-token"],
            auth_header_prefix: "",
            test_path: Some("/shop.json"),
            compatibility_status: "configurable_rest",
            rate_limit_hint: "40 req bucket (REST)",
            docs_url: "https://shopify.dev/docs/api/admin-rest",
            operations: vec![
                op("list_orders", "List Orders", "search", "GET", "/orders.json?status=any", "Fetch store orders"),
                op("list_products", "List Products", "search", "GET", "/products.json", "List catalog products"),
                op("update_order", "Update Order", "update", "PUT", "/orders/{{order_id}}.json", "Tag or update order"),
            ],
        },
        // --- Marketing ---
        IntegrationCatalogEntry {
            id: "mailchimp",
            name: "Mailchimp",
            category: "Marketing",
            icon: "mark_email_unread",
            base_url: "https://{{dc}}.api.mailchimp.com/3.0",
            auth_methods: &["bearer", "basic"],
            auth_header_prefix: "Bearer ",
            test_path: Some("/ping"),
            compatibility_status: "configurable_rest",
            rate_limit_hint: "10 concurrent connections",
            docs_url: "https://mailchimp.com/developer/marketing/api/",
            operations: vec![
                op("add_subscriber", "Add Audience Member", "create", "POST", "/lists/{{list_id}}/members", "Subscribe contact to Mailchimp list"),
                op("list_campaigns", "List Campaigns", "search", "GET", "/campaigns", "List email campaigns"),
            ],
        },
        IntegrationCatalogEntry {
            id: "brevo",
            name: "Brevo (Sendinblue)",
            category: "Marketing",
            icon: "alternate_email",
            base_url: "https://api.brevo.com/v3",
            auth_methods: &["api-key"],
            auth_header_prefix: "",
            test_path: Some("/account"),
            compatibility_status: "configurable_rest",
            rate_limit_hint: "Brevo API tier",
            docs_url: "https://developers.brevo.com/",
            operations: vec![
                op("send_transactional", "Send Transactional Email", "create", "POST", "/smtp/email", "Send HTML/text email via Brevo"),
                op("upsert_contact", "Create/Update Contact", "create", "POST", "/contacts", "Add contact to Brevo CRM"),
            ],
        },
        // --- Developer Tools ---
        IntegrationCatalogEntry {
            id: "github",
            name: "GitHub",
            category: "Developer Tools",
            icon: "code",
            base_url: "https://api.github.com",
            auth_methods: &["bearer", "oauth2"],
            auth_header_prefix: "Bearer ",
            test_path: Some("/user"),
            compatibility_status: "configurable_rest",
            rate_limit_hint: "5,000 req/hr authenticated",
            docs_url: "https://docs.github.com/en/rest",
            operations: vec![
                op("list_issues", "List Repo Issues", "search", "GET", "/repos/{{owner}}/{{repo}}/issues", "List repository issues & PRs"),
                op("create_issue", "Create Issue", "create", "POST", "/repos/{{owner}}/{{repo}}/issues", "Open new GitHub issue"),
                op("create_comment", "Post PR / Issue Comment", "create", "POST", "/repos/{{owner}}/{{repo}}/issues/{{issue_number}}/comments", "Comment on PR or issue"),
            ],
        },
        IntegrationCatalogEntry {
            id: "jira",
            name: "Jira Cloud",
            category: "Developer Tools",
            icon: "bug_report",
            base_url: "https://{{domain}}.atlassian.net/rest/api/3",
            auth_methods: &["basic", "bearer"],
            auth_header_prefix: "Basic ",
            test_path: Some("/myself"),
            compatibility_status: "configurable_rest",
            rate_limit_hint: "Atlassian Cloud tenant limits",
            docs_url: "https://developer.atlassian.com/cloud/jira/platform/rest/v3/",
            operations: vec![
                op("search_jql", "Search Issues (JQL)", "search", "GET", "/search?jql={{jql}}", "Run JQL search"),
                op("create_issue", "Create Issue", "create", "POST", "/issue", "Create Jira ticket"),
            ],
        },
        // --- Cloud, Storage & Productivity ---
        IntegrationCatalogEntry {
            id: "cloudflare",
            name: "Cloudflare",
            category: "Cloud and Storage",
            icon: "shield",
            base_url: "https://api.cloudflare.com/client/v4",
            auth_methods: &["bearer"],
            auth_header_prefix: "Bearer ",
            test_path: Some("/user/tokens/verify"),
            compatibility_status: "configurable_rest",
            rate_limit_hint: "1,200 req/5 min",
            docs_url: "https://developers.cloudflare.com/api/",
            operations: vec![
                op("list_zones", "List Zones", "search", "GET", "/zones", "List DNS zones"),
                op("purge_cache", "Purge Zone Cache", "action", "POST", "/zones/{{zone_id}}/purge_cache", "Purge Cloudflare CDN cache"),
            ],
        },
        IntegrationCatalogEntry {
            id: "notion",
            name: "Notion",
            category: "Productivity",
            icon: "description",
            base_url: "https://api.notion.com/v1",
            auth_methods: &["bearer"],
            auth_header_prefix: "Bearer ",
            test_path: Some("/users/me"),
            compatibility_status: "configurable_rest",
            rate_limit_hint: "3 req/sec avg",
            docs_url: "https://developers.notion.com/reference/intro",
            operations: vec![
                op("query_db", "Query Database", "search", "POST", "/databases/{{database_id}}/query", "Filter & sort Notion database rows"),
                op("create_page", "Create Page", "create", "POST", "/pages", "Create page or database entry"),
                op("search", "Search Workspace", "search", "POST", "/search", "Search accessible Notion pages"),
            ],
        },
        IntegrationCatalogEntry {
            id: "zendesk",
            name: "Zendesk Support",
            category: "Customer Support",
            icon: "support_agent",
            base_url: "https://{{subdomain}}.zendesk.com/api/v2",
            auth_methods: &["bearer", "basic"],
            auth_header_prefix: "Bearer ",
            test_path: Some("/users/me.json"),
            compatibility_status: "configurable_rest",
            rate_limit_hint: "400–700 RPM by plan",
            docs_url: "https://developer.zendesk.com/api-reference/",
            operations: vec![
                op("list_tickets", "List Tickets", "search", "GET", "/tickets.json", "List recent support tickets"),
                op("create_ticket", "Create Ticket", "create", "POST", "/tickets.json", "Open support ticket"),
                op("update_ticket", "Reply / Update Ticket", "update", "PUT", "/tickets/{{ticket_id}}.json", "Update ticket status or add comment"),
            ],
        },
    ]
}

pub fn find_integration(id: &str) -> Option<IntegrationCatalogEntry> {
    integration_catalog().into_iter().find(|e| e.id == id)
}

fn interpolate_simple(template: &str, cred: &HashMap<String, String>, ctx_val: &Value) -> String {
    let mut out = template.to_string();
    let mut pos = 0;
    while let Some(start_rel) = out[pos..].find("{{") {
        let start = pos + start_rel;
        let Some(end_rel) = out[start + 2..].find("}}") else {
            break;
        };
        let end = start + 2 + end_rel;
        let key = out[start + 2..end].trim().to_string();
        let replacement = cred
            .get(&key)
            .cloned()
            .or_else(|| resolve_json_str(ctx_val, &key))
            .unwrap_or_default();
        out.replace_range(start..end + 2, &replacement);
        pos = start + replacement.len();
    }
    out
}

fn resolve_json_str(val: &Value, path: &str) -> Option<String> {
    let mut cur = val;
    for part in path.split('.') {
        cur = cur.get(part)?;
    }
    match cur {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn apply_auth_headers(
    entry: &IntegrationCatalogEntry,
    cred: &HashMap<String, String>,
    headers: &mut HeaderMap,
) {
    headers.insert(
        HeaderName::from_static("user-agent"),
        HeaderValue::from_static("RustFlow-Automation/2.4"),
    );

    if let Some(token) = cred
        .get("api_key")
        .or_else(|| cred.get("token"))
        .or_else(|| cred.get("access_token"))
        .or_else(|| cred.get("bot_token"))
    {
        match entry.id {
            "anthropic" => {
                if let Ok(v) = HeaderValue::from_str(token.trim()) {
                    headers.insert(HeaderName::from_static("x-api-key"), v);
                }
                headers.insert(
                    HeaderName::from_static("anthropic-version"),
                    HeaderValue::from_static("2023-06-01"),
                );
            }
            "shopify" => {
                if let Ok(v) = HeaderValue::from_str(token.trim()) {
                    headers.insert(HeaderName::from_static("x-shopify-access-token"), v);
                }
            }
            "brevo" => {
                if let Ok(v) = HeaderValue::from_str(token.trim()) {
                    headers.insert(HeaderName::from_static("api-key"), v);
                }
            }
            "supabase" => {
                if let Ok(v) = HeaderValue::from_str(token.trim()) {
                    headers.insert(HeaderName::from_static("apikey"), v.clone());
                    if let Ok(b) = HeaderValue::from_str(&format!("Bearer {}", token.trim())) {
                        headers.insert(HeaderName::from_static("authorization"), b);
                    }
                }
            }
            "notion" => {
                if let Ok(v) = HeaderValue::from_str(&format!("Bearer {}", token.trim())) {
                    headers.insert(HeaderName::from_static("authorization"), v);
                }
                headers.insert(
                    HeaderName::from_static("notion-version"),
                    HeaderValue::from_static("2022-06-28"),
                );
            }
            _ if !entry.auth_header_prefix.is_empty() => {
                if let Ok(v) =
                    HeaderValue::from_str(&format!("{}{}", entry.auth_header_prefix, token.trim()))
                {
                    headers.insert(HeaderName::from_static("authorization"), v);
                }
            }
            _ => {}
        }
    } else if let (Some(user), Some(pass)) = (
        cred.get("username").or_else(|| cred.get("api_key")),
        cred.get("password").or_else(|| cred.get("api_secret")),
    ) {
        let pair = format!("{}:{}", user.trim(), pass.trim());
        let encoded = simple_base64(pair.as_bytes());
        if let Ok(v) = HeaderValue::from_str(&format!("Basic {encoded}")) {
            headers.insert(HeaderName::from_static("authorization"), v);
        }
    }
}

fn simple_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

pub async fn execute_integration_operation(
    http: &reqwest::Client,
    integration_id: &str,
    operation_id: &str,
    cred: &HashMap<String, String>,
    input_payload: &Value,
    custom_body: Option<&Value>,
    path_params: &Value,
) -> Result<Value, String> {
    let entry = find_integration(integration_id)
        .ok_or_else(|| format!("Unknown integration '{integration_id}'"))?;
    let op = entry
        .operations
        .iter()
        .find(|o| o.id == operation_id)
        .ok_or_else(|| {
            format!("Unknown operation '{operation_id}' on integration '{integration_id}'")
        })?;

    let mut merged_ctx = match input_payload {
        Value::Object(m) => m.clone(),
        _ => serde_json::Map::new(),
    };
    if let Value::Object(pm) = path_params {
        for (k, v) in pm {
            merged_ctx.insert(k.clone(), v.clone());
        }
    }
    let ctx_val = Value::Object(merged_ctx);

    let base_raw = cred
        .get("base_url")
        .map(String::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(entry.base_url);
    let base_url = interpolate_simple(base_raw, cred, &ctx_val);
    let path = interpolate_simple(op.path, cred, &ctx_val);
    let mut url = format!("{}{}", base_url.trim_end_matches('/'), path);

    if entry.id == "google_gemini" {
        if let Some(key) = cred.get("api_key").filter(|k| !k.is_empty()) {
            let sep = if url.contains('?') { '&' } else { '?' };
            url = format!("{url}{sep}key={}", key.trim());
        }
    }

    let mut headers = HeaderMap::new();
    apply_auth_headers(&entry, cred, &mut headers);

    let method = reqwest::Method::from_bytes(op.method.as_bytes())
        .map_err(|e| format!("Invalid HTTP method: {e}"))?;
    let mut req = http
        .request(method.clone(), &url)
        .headers(headers)
        .timeout(Duration::from_secs(20));

    if method != reqwest::Method::GET && method != reqwest::Method::DELETE {
        let payload = custom_body
            .filter(|v| !v.is_null())
            .unwrap_or(input_payload);
        req = req.json(payload);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("Integration HTTP request failed ({}): {e}", entry.name))?;
    let status = resp.status();
    let retry_after = resp
        .headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let body_text = resp.text().await.unwrap_or_default();
    let parsed: Value = serde_json::from_str(&body_text).unwrap_or(Value::String(body_text));

    if status.as_u16() == 429 {
        return Err(format!(
            "{} rate limited (HTTP 429, Retry-After: {})",
            entry.name,
            retry_after.unwrap_or_else(|| "unspecified".to_string())
        ));
    }

    if !status.is_success() {
        return Err(format!(
            "{} operation '{}' returned HTTP {}: {}",
            entry.name,
            op.id,
            status.as_u16(),
            parsed
        ));
    }

    Ok(json!({
        "integration": entry.id,
        "operation": op.id,
        "http_status": status.as_u16(),
        "data": parsed,
    }))
}

/// Tests an integration credential either via a safe read-only probe endpoint or field validation.
pub async fn test_integration_credential(
    http: &reqwest::Client,
    cred_type: &str,
    cred: &HashMap<String, String>,
) -> Value {
    let Some(entry) = find_integration(cred_type) else {
        return json!({
            "ok": !cred.is_empty(),
            "mode": "field_check",
            "message": if cred.is_empty() {
                "Credential contains no fields"
            } else {
                "Generic HTTP/Custom credential fields present (no live probe configured)"
            },
        });
    };

    let Some(test_path) = entry.test_path else {
        return json!({
            "ok": !cred.is_empty(),
            "mode": "field_check",
            "integration": entry.id,
            "message": if cred.is_empty() {
                "Missing required credential fields"
            } else {
                "Required credential fields present; this integration requires a live workflow call or OAuth callback to test end-to-end"
            },
        });
    };

    let empty = json!({});
    let base_raw = cred
        .get("base_url")
        .map(String::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(entry.base_url);
    let url = format!(
        "{}{}",
        interpolate_simple(base_raw, cred, &empty).trim_end_matches('/'),
        test_path
    );

    if url.contains("{{") {
        return json!({
            "ok": false,
            "mode": "field_check",
            "integration": entry.id,
            "message": "Base URL requires missing instance/subdomain fields before live probe",
        });
    }

    let mut headers = HeaderMap::new();
    apply_auth_headers(&entry, cred, &mut headers);

    match http
        .get(&url)
        .headers(headers)
        .timeout(Duration::from_secs(12))
        .send()
        .await
    {
        Ok(resp) => {
            let code = resp.status().as_u16();
            let ok = resp.status().is_success();
            json!({
                "ok": ok,
                "mode": "live_http_probe",
                "integration": entry.id,
                "http_status": code,
                "message": if ok {
                    format!("Connected to {} (HTTP {code})", entry.name)
                } else {
                    format!("{} returned HTTP {code}", entry.name)
                }
            })
        }
        Err(e) => json!({
            "ok": false,
            "mode": "live_http_probe",
            "integration": entry.id,
            "message": format!("Connection error: {e}"),
        }),
    }
}
