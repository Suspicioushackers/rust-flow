# RustFlow — Section 14 n8n Feature-Parity Audit & Compatibility Register

Generated during Section 14 Governance Audit before platform expansion.

> **Truthfulness Policy:** Every capability below distinguishes explicitly between **Implemented (Server + UI)**, **Configurable REST Connector (Requires Live Sandbox Key to Verify Against External API)**, and **Planned / Next Milestone**. No unverified external API integration is labeled live-tested.

---

## 1. Platform Capability Mapping (n8n -> RustFlow)

| Domain | n8n Capability | RustFlow Equivalent | Status | Notes |
| :--- | :--- | :--- | :--- | :--- |
| **1. Public SaaS** | Signup / Login / Isolated Workspaces | `/api/auth/register`, `/api/auth/login`, per-user `workspaces` | Implemented | Upgraded with profile update, email verification, password reset token flow, GDPR export & deletion |
| | Tiers, Billing Cycles, Invoices, Coupons | `plans`, `subscriptions`, `invoices`, `coupons` | Implemented | Free/Pro/Business/Enterprise with server-side enforcement; payment card tokenization is local/sandbox until Stripe/Razorpay live webhooks are connected |
| **2. Workflow Editor** | Infinite Pan/Zoom Canvas & Minimap | HTML5 + SVG Bezier canvas + Minimap + `Ctrl+K` | Implemented | Overhauled to Google Stitch project `8880368312364659389` |
| | Undo/Redo, Copy/Paste/Duplicate, Multi-Select | Editor history stack, clipboard, selection set | Implemented | `Ctrl+Z` / `Ctrl+Shift+Z`, `Ctrl+C` / `Ctrl+V`, `Delete`, `Ctrl+D` |
| | Sticky Notes & Annotations | `workflows.sticky_notes JSONB` + amber Stitch note cards | Implemented | Drag, edit, delete persisted on save |
| | Pinned / Mock Data | `WorkflowNode.pinned_data` + executor short-circuit | Implemented | Deterministically returns pinned JSON without external network calls |
| | Version History, Diff & Rollback | `workflow_versions` table + `/api/workflows/{id}/versions` | Implemented | Auto-snapshots on save/publish; 1-click rollback |
| | Import / Export JSON (incl. n8n JSON) | `POST /api/workflows/import` + JSON download | Implemented | Maps n8n node types/positions best-effort |
| | Error Workflows & Sub-Workflows | `workflows.error_workflow_id` + `NodeType::SubWorkflow` | Implemented | Depth-guarded sub-workflow calls & automatic failure trigger |
| **3. Node Ecosystem** | Triggers (Webhook, Schedule, Manual, Event) | `WebhookTrigger`, `ScheduleTrigger`, `ManualTrigger`, `EventTrigger` | Implemented | Supports GET/POST/PUT webhooks, interval/cron schedules, workspace events |
| | Logic & Data (`If`, `Switch`, `Loop`, `Merge`, `Filter/Sort`, `SplitOut`, `Delay`) | `IfCondition`, `Switch`, `LoopItems`, `Merge`, `FilterSort`, `SplitOut`, `Delay` | Implemented | Multi-branch port routing (`main`, `true`/`false`, `case_N`, `loop`/`done`) |
| | Resumable Wait / Human Approval | `WaitApproval` + `execution_approvals` + `/api/executions/{id}/approve` | Implemented | Pauses execution checkpoint in Postgres until approved/rejected |
| | HTTP, Code Transform, Data Tables | `HttpRequest`, `CodeTransform`, `DataTable` | Implemented | Sandboxed JSON transform DSL (zero unsafe eval/WASM bloat) |
| **4. App Marketplace** | 60+ Integrations across 14 Categories | `src/integrations.rs` (`GET /api/integrations`) + `IntegrationAction` node | Configurable REST | All 14 categories represented with real REST templates & `POST /api/credentials/{id}/test`; external live OAuth/webhook roundtrips require user-supplied app credentials |
| **5. AI & MCP Ecosystem** | Chat Model & ReAct Tool-Calling Agent | `LlmChat`, `AiAgent` (OpenAI, Anthropic, Gemini, Ollama, Groq, OpenRouter, DeepSeek, Mistral, Perplexity, HuggingFace) | Implemented | Uses user-owned encrypted credentials; provider switchable per node |
| | Vector Memory & RAG | `VectorMemory` (`upsert`/`query`/`delete`) backed by Postgres `vector_documents` | Implemented | Tokenized cosine similarity in Postgres without heavy ML crates |
| | MCP Client | `McpClient` JSON-RPC 2.0 HTTP (`tools/list`, `tools/call`) | Implemented | Connects to remote HTTP MCP servers with credential headers |
| | AI Copilot Assistant | `/api/ai/assist` | Implemented | NL workflow build, node recommendation, optimizer, error explainer, markdown docs |
| **6. Templates** | 25 Categories + Real Usage Stats | `src/templates.rs` + `template_stats` + `community_templates` | Implemented | 25 functional workflows across all 25 categories + real DB import counts |
| **7. Monitoring** | Live SSE Execution Stream, Logs, Retry, Compare | `/api/events`, `/api/executions/*`, `Execution Timeline` | Implemented | Real-time node step events + execution comparison & replay |
| **8. Security & Privacy** | Zero-Knowledge Storage vs Server Execution | Browser Web Crypto `RSA-OAEP-2048` + `AES-256-GCM` vault; server `AES-256-GCM` + `Argon2id` | Implemented | **Important boundary:** `zk_vault` & `is_zk` credentials never decrypt on servers; server-side workflow nodes decrypt non-ZK credentials in memory solely during execution and redact secret values from logs/outputs |
| **9. Admin & Quotas** | Platform Owner Console & Server Quotas | `/api/admin/*`, `billing::enforce_*` | Implemented | Suspends workspaces, configures plans/quotas, monitors MRR & usage |

---

## 2. Explicit Scope & Next Milestones
- **Deferred Native Binary Drivers / Heavy Runtimes:** Native TCP wire drivers (`mongodb`, `mysql`, headless Chromium, Python/Node subprocesses) are intentionally excluded from the single Render Free Tier binary (`0.1 CPU / 512 MB RAM`) to guarantee low memory and fast builds; databases/services operate via REST/GraphQL/HTTP bridges or PostgreSQL.
- **MFA TOTP & SAML SSO:** Hardware/TOTP MFA and SAML enterprise SSO require dedicated issuer secrets and IdP XML metadata exchange; tracked for Milestone 2 enterprise hardening.
- **Live External API Verification:** Any third-party connector in `src/integrations.rs` stays labeled `configurable_rest` until tested with a real credential via `POST /api/credentials/{id}/test` or live workflow run.

---

## 3. Automated & Verification Test Plan
1. **Compilation & Static Analysis:** `cargo check` and `cargo clippy --no-deps --all-targets`.
2. **Engine Unit Tests (`src/executor.rs`, `src/integrations.rs`):** Interpolation (`{{field}}`, `{{$now}}`, `{{$uuid}}`, `{{$vars.*}}`), `if_condition`, `switch`, `loop_items`, `filter_sort`, `split_out`, `pinned_data` short-circuit, `secret` log redaction, and vector cosine similarity scoring.
3. **Security & Crypto Tests (`src/db.rs`, `src/security.rs`):** `Argon2id` hashing/verification, `Aes256Gcm` roundtrip + tamper rejection, private-key rejection filter on `/api/security/public-key`, and `is_zk` server-decryption refusal.
4. **Live Smoke / API Verification (when `DATABASE_URL` is running):** Registration -> isolated workspace creation -> workflow save & versioning -> execution -> human approval pause & resume -> plan quota enforcement -> Stitch UI responsive verification across Landing, Overview, Editor, and Security views.
