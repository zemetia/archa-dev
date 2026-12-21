# CDP spike report (persist-check)

## 3. profile persistence: after restart: Pass

- ok profile dir <out>\data\browser\archa-browser holds a WebView2 user-data folder (EBWebView); entries: ["EBWebView"]
- ok persistent login cookie survived the app restart: `login=ok`
- note session cookie after restart: gone (a session cookie normally does not survive; sites that log in without Max-Age/Expires will ask again, as in Chrome)
