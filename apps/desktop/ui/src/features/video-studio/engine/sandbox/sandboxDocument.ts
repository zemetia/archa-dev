/** Where the app serves the sandbox document and its bundled runtime (see `vite/sandboxRuntimePlugin.ts`). */
export const SANDBOX_DOCUMENT_PATH = '/video-sandbox.html';
export const SANDBOX_RUNTIME_PATH = '/video-sandbox-runtime.js';

function escapeHtmlAttr(value: string): string {
  return value
    .replaceAll('&', '&amp;')
    .replaceAll('"', '&quot;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;');
}

/**
 * Content-Security-Policy for the sandbox document.
 * Allows `'unsafe-eval'` so scene code can be compiled with `new Function`,
 * allows loading only scripts of the app itself (the bundled runtime), blocks all network access.
 */
export function buildSandboxCsp(): string {
  return [
    "default-src 'none'",
    "script-src 'self' 'unsafe-eval'",
    'img-src data: blob:',
    "style-src 'unsafe-inline'",
    "connect-src 'none'",
  ].join('; ');
}

/**
 * Builds the HTML document the isolated sandbox iframe navigates to.
 * The iframe uses `sandbox="allow-scripts"` (opaque origin, no parent access, no storage). It is a real
 * document, not `srcdoc`: in the packaged app (WebView2) a `srcdoc` frame cannot load the runtime script.
 */
export function buildSandboxDocument(runtimePath: string = SANDBOX_RUNTIME_PATH): string {
  const csp = escapeHtmlAttr(buildSandboxCsp());
  const scriptSrc = escapeHtmlAttr(runtimePath);

  return [
    '<!doctype html>',
    '<html lang="en">',
    '<head>',
    '  <meta charset="utf-8">',
    `  <meta http-equiv="Content-Security-Policy" content="${csp}">`,
    '  <style>',
    '    html, body { margin: 0; padding: 0; width: 100%; height: 100%; overflow: hidden; background: #000; }',
    '    canvas { display: block; width: 100%; height: 100%; }',
    '  </style>',
    '</head>',
    '<body>',
    '  <canvas id="stage"></canvas>',
    `  <script src="${scriptSrc}"></script>`,
    '</body>',
    '</html>',
  ].join('\n');
}
