# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

No frontend exists yet. Frontend design starts now; the gateway backend is a
Rust binary (axum) and the future console is a later OpenSpec stage (roadmap
tahap 4: Admin API + usage store first, UI after). The design produced in this
pass is a static HTML/CSS artifact authored for fidelity review; the
production frontend stack (plain static vs framework) is not yet decided and
is recorded as a delegated choice at implementation time.

## Users

One primary user: the gateway operator (owner of this repository) — a
developer running Gatewhy on his own infrastructure, checking that traffic
flows, keys stay healthy, and spend stays understood. A small number of
additional trusted people may use it later ("saya sendiri, dan mungkin akan
ada beberapa orang lagi"). No public audience, no self-serve signup.

## Product Purpose

Gatewhy is a lightweight Rust AI gateway in front of OpenAI-compatible LLM
upstreams. It rotates a pool of upstream API keys (weighted-random,
cooldown on 429, retirement on auth failures), resolves client model aliases
to upstream deployments, optionally injects an operator system prompt per
alias, and relays streaming/non-streaming chat completions. The frontend's
job (design target): give the operator one calm, scannable surface that
answers, at a glance: is the gateway healthy, which keys/models are carrying
traffic, where are errors and throttling coming from, and what did it cost.

## Positioning

One small binary, one config file, no database required to start. The
mechanism nobody else in its class here copies: hot-reloadable TOML config
with validate-before-swap, per-key exponential cooldown (60s→300s) plus
30-minute auth retirement inside a single request's failover loop, and
byte-faithful SSE relay where only the model field is ever rewritten.

## Operating Context

Operator workflow: edit `config.toml`, watch keys retire/return, check
`/v1/models`, inspect gateway logs, verify failover when a key is throttled.
Today there is no UI, no metrics endpoint, no stored usage — those are
roadmap tahap 4 (Admin API + usage store first). The design must therefore
present the console's information architecture truthfully (health, pool,
models/aliases, usage/cost, settings) as demo data labeled synthetic where
it stands in for backend data that does not exist yet.

## Capabilities and Constraints

- Backend today: `POST /v1/chat/completions` (stream + non-stream),
  `GET /v1/models`, `GET /healthz`. One shared gateway key; TOML config with
  hot reload; in-memory pool state only.
- Durable constraints for any frontend: never display plaintext pool keys or
  gateway keys; mask secrets; never claim capabilities the backend lacks
  (no per-client keys, budgets, or cache until the roadmap builds them);
  Spanish/English UI copy is undecided (operator works in Indonesian; the
  design copy language is an open decision, default: Indonesian-first labels
  with technical terms in English where the API uses them).
- Stack decision for the production frontend is deferred; this design pass
  delivers a static HTML artifact that any stack can reproduce.
- Undecided: auth model for the console itself (admin key vs SSO), hosting
  (same binary vs separate static host), dark/light preference.

## Brand Commitments

Project name: Gatewhy ("AI gateway" — the why is routing, pooling, and
control). No logo, palette, or typography exists yet; the visual world is
being created in this design pass and becomes binding once built.

## Evidence on Hand

Repository docs are the evidence base: README.md (status table), docs/
(01 overview … 12 edge cases, ADR-0001…0005), openspec/specs/ (config,
key-pool, prompt-injection, proxy-routing). There are no screenshots,
testimonials, benchmarks, or customer claims; none may be invented.
Demonstration figures in the design (request counts, latency, cost) are
synthetic and must be labeled as such wherever shown.

## Product Principles

1. Operate, don't persuade: this surface serves a working operator, so
   scannability and truth beat expression; brand shows in precision.
2. Show the mechanism: the pool, cooldowns, retirements, and failover are
   the product — the design dramatizes them instead of hiding them behind
   generic stat cards.
3. Never fabricate capability: every number, state, and control implies a
   backend truth; roadmap items are marked as upcoming, not shipped.
4. Secrets are invisible: keys appear as masked identities (name + hash),
   never as plaintext, in every state including errors and empty states.
5. Calm under load: when traffic spikes or keys retire, the surface gets
   clearer, not louder — one place to look, with the exception explained.

## Accessibility & Inclusion

No product-specific requirement established yet. Baseline only: usable
contrast, visible focus, keyboard-reachable controls, and reduced-motion
respect. Revisit when the console's real audience (multiple people) lands.
