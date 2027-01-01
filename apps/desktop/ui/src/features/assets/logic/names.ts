const INVALID_CHARS = /[/\\:*?"<>|]/;
const MAX_NAME_LENGTH = 80;

/** Returns a human-readable error message for an invalid file/folder name, or `null` when valid. */
export function validateName(name: string): string | null {
  const trimmed = name.trim();
  if (trimmed.length === 0) return 'Name cannot be empty';
  if (trimmed.length > MAX_NAME_LENGTH) {
    return `Name must be ${MAX_NAME_LENGTH} characters or fewer`;
  }
  if (trimmed.startsWith('.')) return 'Name cannot start with "."';
  if (INVALID_CHARS.test(trimmed)) {
    return 'Name cannot contain / \\ : * ? " < > |';
  }
  return null;
}
