// Copies text for the user (#1729 FR-021): the browser's async clipboard where it is offered, else a
// hidden field and `execCommand("copy")` (an insecure origin or an old engine). `false` when neither
// worked, so the caller can ask the user to copy the text by hand; nothing is ever read back.
export async function copyText(text: string): Promise<boolean> {
  if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      // Refused (no permission, no focus): fall through to the field.
    }
  }
  return copyThroughField(text);
}

function copyThroughField(text: string): boolean {
  if (typeof document === "undefined" || typeof document.execCommand !== "function") return false;
  const field = document.createElement("textarea");
  field.value = text;
  field.setAttribute("readonly", "");
  field.style.position = "fixed";
  field.style.opacity = "0";
  document.body.appendChild(field);
  try {
    field.select();
    return document.execCommand("copy");
  } catch {
    return false;
  } finally {
    document.body.removeChild(field);
  }
}
