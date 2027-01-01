import sceneRules from '@video-data/scene-rules.json';

const encoder = new TextEncoder();

function byteLength(text: string): number {
  return encoder.encode(text).length;
}

function definesEntry(code: string, entry: string): boolean {
  return (
    code.includes(`function ${entry}`) ||
    code.includes(`${entry} =`) ||
    code.includes(`${entry}=`)
  );
}

/** Drops `// line` and `/* block * /` comments outside string and template literals. */
function stripComments(code: string): string {
  let out = '';
  let quote: string | null = null;
  for (let i = 0; i < code.length; i++) {
    const c = code[i];
    if (quote !== null) {
      out += c;
      if (c === '\\' && i + 1 < code.length) {
        i++;
        out += code[i];
      } else if (c === quote) {
        quote = null;
      }
      continue;
    }
    const next = code[i + 1];
    if (c === '/' && next === '/') {
      i += 2;
      while (i < code.length && code[i] !== '\n') i++;
      if (i < code.length) out += '\n';
    } else if (c === '/' && next === '*') {
      i += 2;
      while (i < code.length && !(code[i] === '*' && code[i + 1] === '/')) i++;
      i++;
    } else if (c === '"' || c === "'" || c === '`') {
      quote = c;
      out += c;
    } else {
      out += c;
    }
  }
  return out;
}

/**
 * TypeScript twin of `validate_scene_code` in `crates/common/archa-video/src/validate.rs`.
 * Returns the full list of problems (empty = valid).
 */
export function validateSceneCode(code: string): string[] {
  const issues: string[] = [];
  const bytes = byteLength(code);
  if (bytes > sceneRules.maxCodeBytes) {
    issues.push(`scene code is ${bytes} bytes, the limit is ${sceneRules.maxCodeBytes}`);
  }
  const stripped = stripComments(code);
  if (!definesEntry(stripped, sceneRules.entry)) {
    issues.push(`scene code must define \`function ${sceneRules.entry}(t, ctx)\``);
  }
  for (const token of sceneRules.forbidden) {
    if (stripped.includes(token)) {
      issues.push(
        `\`${token}\` is not allowed in scene code (animation must depend on t only)`,
      );
    }
  }
  return issues;
}
