---
slug: vh-psr14
wave: '07'
id: 01M9R0SR589VQJY5XNW01BVDGA
title: An imported OpenCode login cannot route models added at sign-in (gpt-6.2-sol)
type: defect
status: open
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Found by Wave 07 Cycle 08b (vh-w8n63), Task 4, 2026-12-13: the factory's reviewer (OpenCode 2.2.1, the owner's ChatGPT login) failed both its runs on vh-yh1jn with `{"type":"error","error":{"type":"provider.no-route","message":"Model unavailable: openai/gpt-6.2-sol"}}`, right after "Imported 1 credential".

Cause, shown by hand outside the factory with OpenCode 2.2.1 in throwaway homes: a home that signed in itself routes `openai/gpt-6.2-sol`; a fresh home that only imported that sign-in's `auth export` answers `provider.no-route` for `gpt-6.2-sol` and routes `gpt-6.1-sol`. OpenCode keeps the models it learns at sign-in outside the credential it exports, so an imported login routes only the models built into the binary (for a ChatGPT login, up to `gpt-6.1-sol` and `gpt-6.1-terra`). Every factory run imports (`opencode --standalone auth import` in `prepare`), so no factory run can use a model added at sign-in.

Cycle 08b moved the reviewer to `openai/gpt-6.1-sol` (its decision 25). This ticket is for using newer models again: find what OpenCode keeps at sign-in that a run needs (its `opencode.db`, a models cache) and whether a run can rebuild it (a refresh before the run, more of the login kept, a `home_sources` entry), keeping the login rules of the RFC's Workers section (what is kept, read-only sources, the one-year check). Check a newer OpenCode first: it may keep the models with the credential.