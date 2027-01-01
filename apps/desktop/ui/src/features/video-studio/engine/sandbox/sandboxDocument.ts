function escapeHtmlAttr(value: string): string {
  return value
    .replaceAll('&', '&amp;')
    .replaceAll('"', '&quot;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;');
}

/**
 * Content-Security-Policy for the sandbox iframe.
 * Allows `'unsafe-eval'` so scene code can be compiled with `new Function`,
 * allows loading only the bundled runtime script, blocks all network access.
 */
export function buildSandboxCsp(runtimeUrl: string): string {
  return [
    "default-src 'none'",
    `script-src 'unsafe-eval' ${runtimeUrl}`,
    'img-src data: blob:',
    "style-src 'unsafe-inline'",
    "connect-src 'none'",
  ].join('; ');
}

/**
 * Builds the `srcdoc` HTML document loaded by the isolated sandbox iframe.
 * The iframe uses `sandbox="allow-scripts"` (opaque origin, no parent access, no storage).
 */
export function buildSandboxDocument(runtimeUrl: string): string {
  const csp = escapeHtmlAttr(buildSandboxCsp(runtimeUrl));
  const scriptSrc = escapeHtmlAttr(runtimeUrl);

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
