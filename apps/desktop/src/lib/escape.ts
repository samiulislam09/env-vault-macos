/**
 * Escaping helpers for the export formats.
 * These must stay in sync with `format_dotenv` in crates/io/src/dotenv.rs.
 */

/** Value safe to put inside a double-quoted shell string (export / docker -e). */
export function shellDoubleQuote(value: string): string {
  return `"${value.replace(/[\\"$`]/g, (c) => `\\${c}`)}"`;
}

/** Value for a .env line; quoted only when it contains special characters. */
export function dotenvValue(value: string): string {
  if (!/[\s"'#\\]/.test(value)) return value;
  const escaped = value
    .replace(/\\/g, "\\\\")
    .replace(/"/g, '\\"')
    .replace(/\r/g, "\\r")
    .replace(/\n/g, "\\n");
  return `"${escaped}"`;
}
