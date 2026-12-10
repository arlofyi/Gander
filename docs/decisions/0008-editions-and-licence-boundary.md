# 0008. Editions and the licence boundary: open core, paid control plane

- Status: Accepted on 2026-11-03 (owner)
- Date: 2026-11-03

## Context

Gander is public under Apache-2.0 (0.1.0 and 0.1.1 are published; that grant cannot be withdrawn
for those versions). The owner wants Gander free for individuals and a paid version for
organisations (teams, companies) with DLP, MDM, team sharing and similar controls.

Forces:

- **Gander has no server.** Every organisational feature (central policy, identity, audit,
  fleet) needs a place that is not one user's PC. Individuals never need it.
- **Security buyers value auditable code.** The part that enforces policy on a device is the part
  a security reviewer wants to read.
- **"Free for individuals, may not be sold" is a noncommercial licence**, not open source: it
  contradicts the README, rules out F-Droid, and the line is fuzzy (a freelancer using Gander for
  client work).
- The owner is the sole copyright holder today (every commit is the owner's), so future versions
  can be licensed freely, as long as outside contributions come in under a CLA or DCO.
- No cloud relay and no telemetry by default are non-negotiables (`docs/security.md`).

## Options

1. **Open core**: the host, the clients and the on-device enforcement stay Apache-2.0; the central
   management plane (Gander Console) is commercial.
2. AGPL-3.0 core plus a commercial dual licence. Gander is not a hosted service, so AGPL's network
   clause has little effect; it needs a CLA and scares some contributors.
3. Source-available core (FSL or BSL, converting to Apache after about two years).
4. Noncommercial core (PolyForm Noncommercial) plus a paid commercial licence (the owner's first
   idea).
5. Fully permissive, revenue from services only (signed builds, support, hosting).

## Decision

**Option 1, open core, with the boundary drawn by architecture, not by who the user is.**

- **Personal edition: Apache-2.0, free, complete.** Preview, Fetch, Stream, pairing, shares,
  audit on the host, every client. It is never crippled to sell an upgrade.
- **Enforcement is open.** Everything that runs on a host or a phone, including the code that
  enforces an organisation's policy (watermarks, mode limits, cache expiry, the policy-source
  layer, managed-configuration readers), stays in this repository under Apache-2.0.
- **Management is commercial.** Gander Console (policy authoring, SSO/SCIM directory, enrolment,
  audit ingest and export, fleet view, licensing) lives in a separate private repository under a
  commercial licence. Default for the Console's source: FSL-1.1-Apache-2.0 (source visible,
  competing commercial use barred, each release Apache after two years) unless the owner chooses
  fully closed when the Console is started.
- **The Console carries policy and audit, never file bytes.** Data paths stay device to device on
  the private network.
- **The name is the moat.** "Gander" is registered as a trademark with a published trademark
  policy; forks may use the code, not the name, the signed builds or the store listings.
- **Outside contributions need a CLA** (default: a short individual CLA granting a licence to the
  owner, so contributed code can also ship in commercial builds); until one is in place, outside
  pull requests are not merged.
- Tiers (Personal, optional Plus, Team, Enterprise) and what each contains are in
  `docs/specs/2026-11-03-editions-and-org-features.md`.

## Consequences

- ADR-0003 is settled: Apache-2.0 for everything in this repository.
- The host needs a policy-source layer (WP-90) so that local, device-managed and Console policy
  plug in without a fork. It is cheap and is the first thing to build.
- Because enforcement is open, anyone could write their own management server (as Headscale did
  for Tailscale). Accepted: the paid value is the Console, identity integration, compliance
  paperwork, signed builds, support and the name, not secrecy of the enforcement code.
- Selling to organisations brings obligations a personal app avoids: security reviews, a pen-test
  report, SOC 2 if the Console is hosted, a support channel, an LTS release line. These are
  human-gated and listed in the plan.
- `README.md` keeps calling the app open source, which stays true.
