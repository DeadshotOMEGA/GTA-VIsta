# Source checks in Preview 10

If a newly added project such as ExtendedShops shows **HTTP 403**, leave the source in place. VIsta saves the address before checking the repository. Follow **View API Usage** to see which service replied, whether a limit applies and when a check can run again.

![Illustrative paused request for ExtendedShops in Preview 10](preview-10-limit.png)

## Reading the status

Open **Settings → API Usage**, below Sources. The panel reads local observations. It sends no test requests. The examples on this page use simulated responses.

![Example of a queued GitHub check with Search and GTA Hub still available](preview-10-usage.png)

- **GitHub Core** covers repository information, release lists and README checks. **GitHub Search** has its own counter. **GTA Hub** is tracked separately. A pause for one leaves the others available.
- Preview 10 requests are anonymous. For current builds see [GitHub connection](github-connection.md). Other software and devices on the same public IP may use the same allowance. Values reflect the most recent response and can change between checks.
- **Running low** means at most a quarter of the reported allowance remains. **Rate limited** shows when requests may resume. Expand the queue to see the affected checks.
- **Available** can appear without numbers when a service provides no quota. **Unknown** means there is no current observation. **Unavailable** means a recent connection or server failure prevented the check.
- Reset times use your local clock. An expired reading is cleared. VIsta waits for a new response before displaying a new allowance.

## What makes a request

| Action | Behavior |
| --- | --- |
| Open VIsta | Show the saved catalog immediately. Check missing and expired data in the background. |
| Switch games, change tabs, remove or disable a source | Rebuild the view from local data. Disabled and removed sources leave the automatic retry queue. Opening VIsta or switching games no longer reapplies changed installation instructions. |
| Add or enable a source | Check only that source. A new repository normally needs its description and release list. |
| Refresh a row in Settings | Check that source's releases or catalog. Reuse fresh repository information. |
| Refresh Mod Library | Recheck releases and catalog indexes for enabled sources. Reuse fresh repository information. |
| Check a project or framework | Read the shared release list for the chosen project or framework. The check does not subscribe you to a new source. |
| Check requirements or Get instructions | Read the selected project's default README on demand. Cache dependency hints, a plain-text installation excerpt of up to 4,096 bytes when available, and the check time. |
| Search or download | Start only from an explicit action. These operations are never placed in the automatic retry queue. |

Release lists and catalog indexes are fresh for one hour. Repository descriptions and README hints and instructions are fresh for 24 hours. Opening a guide reads the saved result locally. Older caches that only contain dependency hints can be refreshed by choosing **Get instructions**. VIsta combines simultaneous requests for the same data and uses saved ETags for conditional catalog and repository checks when available. A valid HTTP 304 updates the check time without replacing the response body.

## What to do when a check fails

| Message | Next step |
| --- | --- |
| HTTP 429 or a 403 that indicates throttling | Let VIsta wait for the provider's retry or reset time. If neither is reported, the delay starts at one minute and increases on repeated limits, up to 16 minutes. |
| Access denied, including an ordinary 403 | Check that the project is public. A private project may be unavailable to this anonymous client. |
| HTTP 404 | Check the repository address and whether the author still publishes this release or file. |
| Timeout, connection failure or server error | Keep using local data. Check your connection or try the affected source again later. |
| Unreadable response or invalid signature | Check the source address and, for signed catalogs, the publisher's key. VIsta retains the last usable data and verifies the signature before trusting a cached catalog. |

When a cooldown expires, VIsta retries eligible metadata checks up to three times per session. A closely repeated wake or focus event shares the same check. A longer cooldown takes precedence. Saved source failures and provider cooldowns survive a restart. One-off project, framework and README retry jobs last only for the open app session. After closing VIsta, you can request those checks again. Downloads, searches, staging, installer launches and changes to game files always require a separate user action.

![Example after the queued check succeeds](preview-10-recovered.png)

## Use a ZIP you downloaded in a browser

If the author’s ZIP is already on your PC, open the project in **Mod Library**, select its release and choose [Import ZIP](preview-24.md). You can do this before attempting a download. VIsta uses the saved release details, so an import does not wait for a host cooldown or retry the network transfer. For a framework, the exact runner package and its publisher checksum must already be known.

## Local data

The profile stays in `%LOCALAPPDATA%\GTAVista` unless you selected a custom data home. The `cache` directory contains the existing catalog, repository responses, advisory framework information and `api-usage.json`. The usage file stores host and quota observations without search text, credentials, request URLs or response bodies. Previous cache formats remain readable. A failed request can update an error record while leaving a previously validated payload intact.
