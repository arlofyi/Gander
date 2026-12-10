# Plan: editions and organisation features (eventual)

- Date: 2026-11-03
- Spec: [2026-11-03-editions-and-org-features](../specs/2026-11-03-editions-and-org-features.md)
- Decision: [ADR-0008](../decisions/0008-editions-and-licence-boundary.md)
- Status: **backlog, not scheduled.** Nothing here starts before the owner schedules it. The
  personal product comes first: the human-gated Phase 2 runs, signing (WP-81), the external
  review (WP-85) and the Phase 3 packages that matter to individuals.

Work packages use the master plan's format (`2026-11-01-master-plan.md`, section 4): goal, depends
on, touches, verify, done. IDs WP-90..9F are new; WP-74..78 extend Phase 4 with individual value
adds. Legend as in the roadmap: **[auto]** an autonomous session can build and verify it,
**[device]** needs a physical phone, **[human]** needs the owner.

## Stage E0: foundations (cheap; can run any time after the personal 1.0 work)

**WP-90 Policy-source layer** [auto] → none  
Goal: the host evaluates an `EffectivePolicy` merged from `PolicySource`s instead of reading the
config files directly (spec 5.1). Only `LocalSource` exists at first, so behaviour is unchanged.
Touches: `host/gander-core/src/policy/` (new `source.rs`, `effective.rs`), `gander-core/src/config`,
the API handlers in `host/gander-host/src/api/`, `protocol/openapi.yaml` (`policy_denied` reason),
test vectors for the merge rules.  
Verify: `cargo xtask test-all`; `cargo xtask e2e-host` unchanged pass count; new unit tests for
every merge rule (AND, intersect, min, union) and for "policy only narrows" (a fragment that tries
to grant is ignored and logged).  
Done: every allow/refuse decision goes through `EffectivePolicy`, and each refusal names its source.

**WP-91 Android managed configurations** [auto] → WP-90  
Goal: `app_restrictions.xml` schema and a reader (`RestrictionsManager`); keys for the phone-side
controls (screenshot blocking, cache maximum age, open-in allowed, clipboard, Console URL,
enrolment token). The app shows "Managed by <org>" when any key is set.  
Verify: JVM tests for parsing and merge; an instrumented test that sets restrictions through
`DevicePolicyManager` on the AVD with a test device-owner app (or `adb shell dpm`).  
Done: an EMM can configure the app with no Gander-specific code on its side.

**WP-92 Windows managed policy and per-machine MSI** [auto], install test [human] → WP-90  
Goal: `WindowsManagedSource` reading `HKLM\Software\Policies\Gander` then `HKCU\...`; ADMX/ADML
templates in `installer/policy/`; a per-machine MSI variant with silent properties
(`CONSOLE_URL`, `ENROLL_TOKEN`) alongside the per-user MSI.  
Verify: unit tests with a fake registry; `cargo xtask installer-check` extended to validate the
ADMX against its schema and both MSIs; the per-machine install is a human test on a VM.  
Done: an admin can set Gander policy through Group Policy or Intune and deploy it silently.

**WP-93 Managed-state UI** [auto] → WP-90  
Goal: "Managed by <org>" in the host window and the app, listing active policy areas, audit
forwarding state and policy age (spec invariant 4).  
Verify: `--ui-smoke` renders the managed state; mockups added to `docs/design/mockups/index.html`
and `cargo xtask mockups` run.

## Stage E1: Team edition (needs H1-H5 first)

**WP-94 Console skeleton** [auto] → WP-90, ADR for the Console stack  
Goal: the separate private repository (`gander-console`), commercial or FSL licence, Rust API +
Postgres + web UI; organisations, users, groups, devices; admin sign-in.  
Verify: its own CI; an integration test that runs the Console in a container.

**WP-95 Enrolment and signed policy bundles** [auto] → WP-94  
Goal: enrolment tokens, host and phone enrolment, the organisation signing key pinned at
enrolment, `ConsoleSource` pulling signed bundles with expiry (default 7 days) and fail-closed for
managed shares only.  
Verify: e2e test with a local Console: enrol, receive policy, tamper with a bundle (refused),
expire the bundle (managed shares refused, personal shares still served), unreachable Console.

**WP-96 SSO** [auto] → WP-95  
Goal: OIDC sign-in (Entra ID, Google Workspace, Okta tested against their developer tenants) for
the Console and, optionally, in the app at enrolment; pairing may be required to match the
enrolled user.  
Verify: tests against a local OIDC provider (for example a containerised Keycloak); real tenants
are a human step.

**WP-97 Central policy** [auto] → WP-95  
Goal: Console authoring for spec O3 (modes per group, share templates, Fetch limits, file types,
app catalogue, clipboard, session limits).  
Verify: e2e: a policy change in the Console changes the host's refusals within one refresh.

**WP-98 Team sharing** [auto] → WP-97, WP-71  
Goal: spec O6: shared hosts with group shares, request access with time-boxed approval on the host
or Console, central guest shares, break-glass with reason.  
Verify: e2e cases for request, approve, expire, revoke; audit events for each.

**WP-99 Audit forwarding and fleet view** [auto] → WP-95  
Goal: batched, hash-chained audit forwarding when enabled (spec O5 first half) and the fleet view
(spec O7: inventory, versions, last seen, Console kill switch and revoke-all).  
Verify: e2e: events arrive in order with an intact chain; a dropped batch is detected; revoke-all
ends sessions and refuses tokens within one refresh.

Gate **GE1 (Team ready)**: WP-90..99 done, `test-all` and every e2e green, an external review of
the Console and the enrolment path (human), the human items H1-H6 closed.

## Stage E2: Enterprise edition

**WP-9A DLP controls** [auto], feel [device] → WP-97  
Goal: spec O4: host-rendered watermark on previews and Stream video; `FLAG_SECURE`; Fetch rules
(refuse, encrypted cache only, managed apps only); maximum offline age and remote wipe.  
Verify: decoded Stream frames in `e2e-stream` contain the watermark (pixel check, as the parked
box check does today); instrumented tests for screenshot blocking and wipe.

**WP-9B Sensitivity labels** [auto] → WP-9A  
Goal: read Microsoft Purview labels on the host (label metadata in Office and PDF files, MIP SDK
only if needed and its licence allows); map labels to mode limits.  
Verify: fixture files with labels; unit tests for the mapping; a real tenant check is human.

**WP-9C SCIM, SIEM export, device compliance, self-hosted Console** [auto] → WP-96, WP-99  
Goal: SCIM 2.0 provisioning and deprovisioning (revoke within 5 minutes); syslog/TLS, Splunk HEC,
Sentinel and JSON export with retention; compliance checks (spec O8, Play Integrity on device);
the self-hosted Console package (container + Postgres, upgrade path).  
Verify: SCIM conformance tests; export tests against local receivers; Play Integrity needs a
device and a Play listing [device][human].

Later in E2, each needing its own ADR: corporate network trust adapters (spec O9), optional Stream
session recording (spec O5), unattended hosts for organisations (spec O10, after WP-65 and WP-70).

Gate **GE2 (Enterprise ready)**: GE1 plus WP-9A..9C, a pen test of host, client and Console
(human), the security pack (whitepaper, data-flow diagram, DPA template), an LTS branch.

## Stage E3: individuals

**WP-9D Local-AI spike** [auto] → none  
Goal: measure semantic search, OCR and PDF Q&A with local models on this laptop (RAM, VRAM/NPU,
load time, latency, quality on a fixture set) within the host-footprint budget; write
`docs/specs/<date>-local-ai-findings.md`; decide Personal, Plus or not at all.

**WP-9E Onboarding without a private network** [auto] → ADR + threat review [human]  
Goal: guided Tailscale setup in the app, and the LAN-only mode from spec 8.1 only if its ADR is
accepted.

**WP-9F Entitlements** [auto] → WP-94  
Goal: the signed entitlement file (spec 5.4), seat counting in the Console, the Plus unlock if
WP-9D says Plus exists.

Phase 4 additions (individual value adds, Personal edition; see the master plan):
WP-74 cross-host search and Recent · WP-75 pinned offline folders · WP-76 send to PC (needs
WP-61) · WP-77 media playback with host transcoding · WP-78 guided Tailscale onboarding (the
non-LAN half of WP-9E).

## Human-gated items (no autonomous run may attempt these)

- **H1 Trademark:** search and register "Gander" (classes 9 and 42), then publish a trademark
  policy in the repository.
- **H2 CLA:** choose the text (default: short individual CLA), add a CLA check to pull requests;
  until then, no outside pull request is merged.
- **H3 Legal entity and billing:** the company that sells the Console, payment provider, terms of
  service, DPA, privacy policy for the Console.
- **H4 Console licence:** confirm FSL-1.1-Apache-2.0 or fully closed (default FSL).
- **H5 Customer discovery:** 5 to 10 conversations with IT or security people in the first
  vertical (default legal and accounting) before WP-94 starts; record findings in
  `docs/research/`.
- **H6 Third-party app licensing:** legal read on Microsoft Office (and other catalogue apps)
  remote-use terms for shared hosts.
- **H7 Security:** external review of the Console and enrolment (GE1), pen test (GE2), SOC 2 if the
  Console is hosted.
- **H8 Accounts:** EMM test tenants (Intune), Entra/Google/Okta developer tenants, a Play listing
  for Play Integrity.

## Done means

GE1 passed for a Team release, GE2 for an Enterprise release, and for each: CHANGELOG entries,
`docs/architecture.md` and `docs/security.md` updated with the Console and the policy layer, and
`docs/context.md` current.
