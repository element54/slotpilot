// The `@font-face` rules of the certificate designs on the page
// (certificates/OwnDesign.svelte): one <style> per set of rules, however
// many certificates of a design the page shows, removed with the last.

const styles = new Map<string, { element: HTMLStyleElement; users: number }>();

/** Puts `css` into the page's head while it is used; the function given
 * back ends one use. */
export function useFontCss(css: string): () => void {
  let entry = styles.get(css);
  if (entry === undefined) {
    const element = document.createElement('style');
    element.dataset.certificateFonts = '';
    element.textContent = css;
    document.head.append(element);
    entry = { element, users: 0 };
    styles.set(css, entry);
  }
  entry.users += 1;
  const used = entry;
  return () => {
    used.users -= 1;
    if (used.users > 0) return;
    used.element.remove();
    styles.delete(css);
  };
}
