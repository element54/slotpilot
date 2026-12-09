// The part of libheif-js's ES module (wasm inlined) that `photo.ts` uses.
declare module 'libheif-js/libheif-wasm/libheif-bundle.mjs' {
  interface HeifImage {
    get_width(): number;
    get_height(): number;
    is_primary(): boolean;
    /** Decodes into `target` (RGBA) and calls back with it, or with `null` on failure. */
    display(target: ImageData, done: (shown: ImageData | null) => void): void;
    free(): void;
  }

  interface Libheif {
    HeifDecoder: new () => { decode(bytes: Uint8Array): HeifImage[] };
  }

  const load: () => Libheif;
  export default load;
}
