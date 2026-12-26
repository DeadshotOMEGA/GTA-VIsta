# Connect GitHub in GTA VIsta

Windows x64 · 0.1.1-preview.31

Open **Settings → API Usage**. Anonymous access remains the default. A typical personal GitHub account has [5,000 authenticated core requests per hour](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api), shared with other clients using that account. Search has its own allowance. Check the live numbers and reset countdown after connecting. GitHub may also apply temporary secondary limits.

## Connect with a personal access token

1. Choose **Use personal access token → Create token on GitHub**. You can also open [GitHub’s fine-grained token form](https://github.com/settings/personal-access-tokens/new).
2. Name it GTA VIsta and choose an expiration date. Use your personal account, public repositories only and no extra permissions. Avoid credentials that grant private repository or write access.
3. Generate the token. Paste it into the password field in VIsta and select **Connect**. Clear the clipboard afterward. Never include a token in a support request.
4. Confirm that the displayed username matches your account. VIsta validates the token with GitHub before saving it. Previously rate-limited GitHub sources can retry. Refresh the library to check other sources.

## Sign in with a browser

For this local build, **Sign in with GitHub** asks for a public OAuth client ID. Use a GitHub OAuth app you control with [Device Flow enabled](https://docs.github.com/en/apps/oauth-apps/building-oauth-apps/authorizing-oauth-apps#device-flow). A developer can set VISTA_GITHUB_CLIENT_ID when compiling to skip this prompt. No client secret is needed.

Enter the displayed code at [github.com/login/device](https://github.com/login/device). Verify the app and account before approving. Leave Settings open while VIsta checks the result. If the code expires, start again. Cancel stops local polling.

## Disconnect or replace a credential

Select **Disconnect GitHub** to delete the saved VIsta credential from Windows Credential Manager and switch to anonymous access. Connect again to change accounts. To revoke access at GitHub, delete the token or revoke the authorized OAuth app in GitHub Settings. If GitHub rejects a saved credential with HTTP 401, VIsta drops it and subsequent requests use anonymous access.

The desktop app stores the credential under GTA VIsta/GitHub/Public API for the Windows user. The account is shared across games. VIsta attaches the credential to GitHub repository and search API reads. GitHub login and validation use fixed endpoints. Authenticated requests do not follow redirects. File transfers, GTA Hub and the official registry continue to use their existing access paths. Provider caching, backoff, and usage counters still apply.
