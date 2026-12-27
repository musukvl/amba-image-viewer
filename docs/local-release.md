# Local release verification

## Evidence

Keep raw logs, screenshots and hardware notes in a private directory under the ignored `reports/` folder. Each attempt gets its own directory. Keep the first failure alongside any retry. Redact personal names, account identifiers, photo paths and mount addresses before sharing results.

Save a sanitized summary with the release ticket or in a versioned release record. Include the commit SHA, clean or dirty checkout, application version, date, OS and architecture, Node and Rust versions, commands, results, unresolved failures and any missing hardware. For each artifact include the filename, SHA-256 digest, signing or notarization status and whether it was installed, extracted or run directly. A build or a simulated provider alone cannot verify a shipped package or a live account.
