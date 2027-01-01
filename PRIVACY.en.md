# Vaultine Browser Extension Privacy Policy

> Effective date: 2027-01-01 · Applies to: Vaultine browser extension (Chrome / Edge / Chromium build, including the local Native Messaging component `io.vaultine.bridge`)  
> [简体中文](PRIVACY.md)

Vaultine is the browser companion extension for the local password manager Vaultine. This policy explains what data the extension accesses, how that data is used and stored, and how you stay in control of it.

## 1. Data We Access

The extension accesses only the minimum data required to fill and manage login credentials:

- **Authentication information**: the usernames and passwords you store in your local Vaultine vault; the username and password you explicitly choose to save from a web login form.
- **Personally identifiable information**: a login account may contain a username, email address or phone number as a login identifier; it is treated only as an account identifier.
- **Website content**: the URL / domain of the active tab (for site matching), and the contents of visible username / password input fields in login, sign-up or password-change forms on the page.
- **Local settings**: the per-site "autofill on this site" domain switches you enable, and your password generator length and character-set preferences.

The extension does not read page content unrelated to login forms, does not collect health, financial or payment information, personal communications, location, user activity (such as global clicks, mouse, scrolling or keystroke logging) or web browsing history, and uses no cookies, analytics or advertising SDKs.

## 2. How We Use the Data

The data above is used solely for the single purpose of providing the extension's core features:

1. Match login entries from the local vault against the current site's domain, and after you click "Fill" or enable autofill for that site, fill the selected username and password into the web login form.
2. After you explicitly click "Save this site's account" and confirm, send the username and password read from the web form to the local Vaultine desktop app, which confirms again and writes them into your local vault.
3. Based on the login / sign-up / change-password fields on the page, ask the local Vaultine desktop app to generate a strong password and fill it into the form.
4. Store your per-site autofill switches and password generator preferences.

The extension never uses data for advertising, user profiling, content recommendation, credit assessment or any purpose unrelated to the above.

## 3. Local Processing, Storage and Retention

- **No upload**: the extension sends no data to the developer or any third-party server and makes no remote network requests; communication between the extension and the local Vaultine desktop app happens only via Native Messaging between local processes.
- **No credential caching**: the extension never writes usernames, passwords, verification codes or page content to extension storage or logs. Credentials stay in memory only until filling completes, then are released.
- **Local extension storage**: `chrome.storage.local` stores only per-site autofill switches and password generator preferences, kept in your current browser profile on this machine; turning a site switch off or uninstalling the extension clears them.
- **Local vault**: accounts and passwords you confirm saving are stored by the local Vaultine desktop app in an encrypted vault file on your own device, protected by your master password; see the project documentation for the desktop app's data handling. The developer cannot access your device or vault.
- **Retention**: extension-side settings are kept until you turn them off or uninstall the extension; vault data is kept until you delete the entry or vault in the desktop app.

## 4. Sharing and Disclosure

We do not sell, rent, trade or transfer your data to any third party; we do not share data outside the approved use cases; we do not use data for creditworthiness or lending purposes. Apart from actions you trigger in the browser that invoke local desktop features, the extension itself transmits nothing to any remote party.

## 5. Your Controls

- Autofill is off by default and only takes effect for each site you explicitly enable it on; you can turn a site switch off at any time in the extension popup.
- You can cancel saving at any time in the extension, or uninstall the extension to clear its local settings.
- You can lock the Vaultine desktop vault at any time; while locked, the extension cannot read any credentials.
- You can delete vault entries, snapshots or the entire vault in the desktop app.

## 6. Security

The extension declares only the minimum permissions required for its single purpose (`nativeMessaging`, `scripting`, `storage` and `http://*/*`, `https://*/*` host permissions), loads no remote code, and uses no `eval` or dynamic remote scripts. Communication with the desktop app is limited to local Native Messaging / local named pipes; passwords enter the page DOM only at the moment of filling, and forms are never submitted automatically.

## 7. Policy Updates and Contact

This policy is updated as extension features change; the latest version is published in the project repository <https://github.com/AZE-BlackCore/Vaultine> (mirror: <https://gitcode.com/AZE-BlackCore/Vaultine>). For privacy questions or requests, contact us via the issue tracker: <https://github.com/AZE-BlackCore/Vaultine/issues>.
