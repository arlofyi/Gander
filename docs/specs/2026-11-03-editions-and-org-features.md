# Spec: editions and organisation features

- Date: 2026-11-03
- Status: Accepted direction (owner, 2026-11-03); not scheduled. Eventual work, after the
  personal product is solid (Phases 3 and 4 and the release-engineering packages come first).
- Decision record: [ADR-0008](../decisions/0008-editions-and-licence-boundary.md)
- Plan: [2026-11-03-editions-and-org-features](../plans/2026-11-03-editions-and-org-features.md)

## 1. Goal

Make Gander useful to organisations (teams, companies, regulated sectors) and sell that, while the
personal app stays free, open source and complete. Add value for individuals at the same time so
the free product keeps growing.

Non-goals:

- No cloud relay of file bytes, in any edition.
- No telemetry by default, in any edition. Organisational audit is configured by an admin and shown
  to the user; it is not product telemetry.
- Not a sync service (Dropbox, OneDrive) and not a whole-desktop remote-control tool (TeamViewer,
  AnyDesk). Gander stays per-file, user-chosen and private-network first.

## 2. Positioning

Gander sits between file sync and remote desktop. For an organisation the pitch is
**"view, don't take"**: in Stream mode the file never leaves the computer, and in Preview mode
only a rendering does. That is DLP built into the design, and it is the lead for legal, finance,
healthcare and engineering buyers.

## 3. Editions

| Edition | Price | Licence | Contents |
| --- | --- | --- | --- |
| **Personal** | Free | Apache-2.0 | Everything in this repository: host, every client, Preview / Fetch / Stream, pairing, shares, host audit, kill switch, and the individual value adds in section 8 |
| **Plus** (optional) | Small subscription or one-off | Apache client, paid feature unlock or add-on | Local-AI features run on the host (section 8.2), priority support. Decide after WP-9D shows the AI features are worth paying for; may never ship |
| **Team** | Per seat | Console commercial | Gander Console (hosted), enrolment, basic SSO, central shares and mode limits, shared hosts, request access, guest shares, audit view, fleet view |
| **Enterprise** | Per seat, annual | Console commercial | Team plus DLP controls, MDM/MAM integration, SCIM, SIEM export, sensitivity labels, device compliance, self-hosted Console, SLA, LTS releases, security pack (pen test, whitepaper, SOC 2 if hosted) |

Prices are hypotheses until customer discovery (human item H5 in the plan).

Rule: **nothing moves from Personal into a paid tier.** A feature an individual needs on their own
devices is Personal. A feature that only makes sense when someone else (an admin) controls the
devices is Team or Enterprise.

## 4. Invariants (all editions)

1. The non-negotiables in `docs/security.md` hold unchanged: narrow binding, deny by default,
   per-segment path resolution, pairing on top of the private network, no arbitrary execution,
   visible host, kill switch, no secrets in logs.
2. File bytes travel only device to device. The Console never sees file contents, file names are
   sent only inside audit events an admin enabled, and thumbnails never.
3. **Policy only narrows.** A managed policy can remove permissions; it can never grant something
   the host owner has not shared, and it can never switch off the host's visibility (tray state,
   notification, kill switch).
4. **The user always knows the device is managed**: a "Managed by <org>" line in the host window
   and the app, listing which policy areas are in force and whether audit is forwarded.
5. Unreachable Console: the host keeps the last signed policy until it expires (default 7 days),
   then fails closed for managed shares only (personal shares on the same host are unaffected).
6. Licensing is checked offline: a signed entitlement file, no phone-home.

## 5. Architecture

### 5.1 Policy-source layer (in the open host)

Today the host reads `config.toml`, `devices.toml` and `apps.toml` (`gander_core::config`) and
evaluates them in `gander_core::policy` and the API handlers. The new layer sits between them:

```
 local config files  ─┐
 device management    ├─> PolicySource (trait) ─> merge: most restrictive wins ─> EffectivePolicy
 (registry / ADMX,    │                                                              │
  Android managed     │                                                     API handlers, stream
  configurations)     │                                                     policy, UI, audit
 Console bundle       ┘   (signed, cached, expiring)
```

- `PolicySource` returns a typed `PolicyFragment` (share rules, mode limits, DLP settings, audit
  settings) with its origin. `EffectivePolicy` records, for every value, which source set it, so
  the UI can say why something is refused ("blocked by your organisation").
- Sources: `LocalSource` (today's files; always present), `WindowsManagedSource`
  (`HKLM\Software\Policies\Gander` then `HKCU\...`, written by GPO or Intune from an ADMX
  template), `ConsoleSource` (a policy bundle signed with the organisation's key, pinned at
  enrolment).
- Merge rules per field: booleans that allow something are AND-ed, lists of allowed things are
  intersected, limits take the minimum, lists of refused things are unioned.
- New refusal reason in the protocol: `policy_denied` with the source (`organisation`), so the
  client explains it like the existing honest reasons.

### 5.2 Android client

- Reads **Android Enterprise managed configurations** (`RestrictionsManager`, an
  `app_restrictions.xml` schema). Works with Intune, Workspace ONE, Jamf, Google's EMM and any
  other EMM with no vendor code.
- Applies the same `EffectivePolicy` model as the host for the parts the phone enforces (screenshot
  blocking, cache rules, open-in rules, clipboard).
- iOS (when WP-62 exists): the same keys through AppConfig.

### 5.3 Gander Console (commercial, separate repository)

- Components: directory (users, groups, devices; SSO with OIDC and SAML; SCIM 2.0 provisioning),
  enrolment, policy authoring and signing, audit ingest, fleet view, entitlements.
- Enrolment: an admin creates an enrolment token; the host (and phone) enrol over HTTPS, receive
  the organisation's public signing key and the device's identity, and from then on pull signed
  policy bundles and push audit batches. The host's own pairing still happens and is still
  approved on the host; enrolment adds an organisation identity, it does not replace pairing.
- Data the Console stores: users, groups, devices, policy, audit events the admin enabled. Never
  file contents, thumbnails, tokens or pairing secrets.
- Deployment: hosted (Team, Enterprise) and self-hosted (Enterprise; one container plus Postgres).
- Stack default (new ADR when started): Rust (axum) API and Postgres, sharing `gander-core` types;
  TypeScript web UI. The control channel uses the same pinned-TLS discipline as the host.

### 5.4 Licence enforcement

A signed entitlement file (organisation, edition, seats, expiry) checked by the Console, and by
the host only to show "managed under <edition>". Over-seat use warns, never locks people out of
their files. The open host does not contain paid-feature switches; paid value is in the Console.

## 6. Organisation features

Each item has an ID used by the plan.

**O1 Managed configuration.** Android managed configurations; Windows ADMX/ADML templates and the
registry policy reader; a **per-machine MSI** variant (today's MSI is per-user) for Intune and
Configuration Manager, with silent install properties (enrolment token, Console URL).

**O2 Enrolment and identity.** Console enrolment of hosts and phones; SSO sign-in in the app;
SCIM provisioning and deprovisioning (deprovisioning revokes every device token of that user
within one policy refresh, target under 5 minutes); pairing can be required to match the enrolled
user (the Tailscale login recorded at pairing must belong to that user).

**O3 Central policy.** Per group: which modes are allowed (Preview only, no Fetch, Stream only),
share templates (an admin defines that `%USERPROFILE%\Documents\Projects` may be shared,
read-only), maximum Fetch size, allowed and refused file types, the Stream app catalogue
(approved handlers pushed centrally), clipboard on or off, session length limits, idle timeout.

**O4 DLP controls.**

- Watermark on previews and on the Stream video: user, device, time, optional custom text;
  rendered by the host into the pixels (a client cannot strip it).
- Screenshot and screen-recording blocking on the phone (`FLAG_SECURE`; iOS: capture detection,
  stated as best effort).
- Fetch rules: refuse, or allow only into the app's encrypted cache (no "open with" another app),
  or allow into managed apps only (Android work profile).
- Cache encryption (already Keystore-backed), maximum offline age, remote wipe of fetched files on
  revoke or deprovision.
- Microsoft Purview sensitivity labels: read the label on the host (MIP SDK or the file's label
  metadata) and map labels to mode limits ("Confidential: Preview and Stream only").
- Content inspection (PII patterns) is out of scope until a customer asks; it is heavy, and false
  positives hurt.

**O5 Audit export.** The host's existing audit log (`gander-host/src/audit.rs`) forwarded in
batches to the Console when the admin enables it; export to syslog (RFC 5424, TLS), Splunk HEC,
Microsoft Sentinel and plain JSON download; retention settings; a hash chain over each batch so
gaps and edits are visible. Optional recording of Stream sessions (Enterprise, off by default,
announced on the phone and the host while recording, stored on the host or an admin-chosen share,
never in the Console).

**O6 Team sharing.**

- Shared hosts: one machine (lab, CAD, render, reception PC) that many enrolled users reach, with
  group-based shares instead of per-device shares.
- Request access: a user asks for a folder or a Stream session; the machine's owner or an admin
  approves on the host or in the Console; time-boxed.
- Guest shares with expiry (WP-71) for contractors, managed centrally.
- Break-glass: an admin can grant time-boxed access with mandatory reason and audit.

**O7 Fleet.** Inventory of hosts and phones (version, OS build, last seen, policy version,
compliance), staged update rings, Console-wide kill switch and revoke-all, LTS release line.

**O8 Device compliance.** Before a phone may connect to a managed share: Play Integrity verdict,
not rooted, screen lock set, minimum OS patch level, work profile if required. Hosts: minimum
Gander version and Windows build.

**O9 Corporate networks.** Trust adapters beyond Tailscale for zero-trust network products
(Cloudflare WARP / Zero Trust, Zscaler Private Access, Entra Private Access, NetBird), and a
corporate private CA option for the host certificate in addition to SPKI pinning.

**O10 Unattended and headless hosts.** Depends on WP-65 (headless Preview/Fetch service) and WP-70
(unattended Stream threat review). For organisations this unlocks lab and workstation access and
is probably the most valuable paid capability; it is built only after that threat review.

## 7. Risks

| Risk | Mitigation |
| --- | --- |
| Office and other vendors' licences restrict remote use of their apps | Legal read before selling Stream for shared hosts (H6); the app catalogue can carry per-app "allowed on shared hosts" flags |
| Someone builds an open management server (a "Headscale for Gander") | Accepted (ADR-0008); compete on Console quality, identity integration, compliance, support and the name |
| Security liability when selling to organisations | External review (WP-85) before any paid release; pen test; SOC 2 if hosted; bug bounty later |
| Support load | Paid tiers include support; Personal support is community only |
| Store policies (Play for managed configurations is fine; Apple 4.2.7 for Stream) | Stream on iOS stays behind its review-risk flag; paid features never depend on the iOS Stream path |
| Trust: "the free app is a funnel and will be crippled" | The rule in section 3, written into the README |
| The "no telemetry" promise read as broken by audit forwarding | Audit forwarding is off unless an admin enables it, shown on every managed device (invariant 4) |

## 8. Value adds for individuals

### 8.1 Personal edition (free)

- **Easier onboarding.** Requiring a private network is the biggest adoption barrier. Options: a
  guided Tailscale setup inside the app, and a **LAN-only mode** (home Wi-Fi without a VPN). A LAN
  mode changes the first gate in `docs/security.md`, so it needs its own ADR and threat review
  before it is built.
- Search and Recent across all paired computers at once.
- Pinned offline folders: a one-way, on-demand copy kept fresh while on the private network (not
  two-way sync).
- Send to PC: open a link on the computer, print a file there, drop a file into a chosen folder
  (needs write shares, WP-61).
- Media playback with transcoding on the host's GPU (Media Foundation), for video too large or in
  a format the phone cannot play.
- Already planned and still Personal: iOS/iPadOS client, macOS and Linux hosts, write shares,
  guest shares with expiry, away mode, Wake-on-LAN, desktop-to-desktop, pen pressure.

### 8.2 Plus candidates: local AI on the host

Fits Gander's core idea, choosing which device spends its resources, and nothing leaves the
private network. Runs on the host's GPU or NPU with a local model, never a cloud API by default.

- Semantic search ("the invoice from March", "photos of the whiteboard").
- OCR of scans and photos, so their text becomes searchable.
- Summarise or ask about a long PDF on the host before fetching it.

Start with a spike (WP-9D) measuring footprint, speed and quality on this laptop's hardware; decide
Personal or Plus from the result. The host-footprint budget (`2026-11-02-host-footprint.md`)
applies: models load on demand and unload when idle.

## 9. Open questions (defaults taken if unanswered)

- Console source licence: FSL-1.1-Apache-2.0. (default)
- CLA text: a short individual CLA; a DCO alone is not enough for dual use. (default)
- Policy expiry when the Console is unreachable: 7 days. (default)
- Plus edition: undecided until WP-9D; may never exist. (default: do not ship)
- First vertical for customer discovery: legal and accounting firms ("view, don't take").
  (default)
