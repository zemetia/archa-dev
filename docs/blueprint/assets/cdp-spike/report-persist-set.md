# CDP spike report (persist-set)

## 3. profile persistence: set: Pass

- ok profile dir <out>\data\browser\archa-browser holds a WebView2 user-data folder (EBWebView); entries: ["EBWebView"]
- ok cookies set before exit: `login=ok; session=s1` (login has Max-Age=86400, session is a session cookie)
- note now the app exits; run again with ARCHA_CDP_SPIKE=persist-check
