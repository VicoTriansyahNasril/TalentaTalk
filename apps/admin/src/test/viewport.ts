/**
 * `window.matchMedia` for jsdom (which has none), driven by a fake viewport width so MUI's
 * `useMediaQuery` and breakpoints behave like a real browser. Default: desktop (1280 px).
 */
export const DESKTOP_WIDTH = 1280

let width = DESKTOP_WIDTH

function matches(query: string): boolean {
  const min = [...query.matchAll(/min-width:\s*([\d.]+)px/g)].map((m) => Number(m[1]))
  const max = [...query.matchAll(/max-width:\s*([\d.]+)px/g)].map((m) => Number(m[1]))
  return min.every((v) => width >= v) && max.every((v) => width <= v)
}

export function installMatchMedia() {
  Object.defineProperty(window, 'matchMedia', {
    configurable: true,
    writable: true,
    value: (query: string): MediaQueryList => ({
      matches: matches(query),
      media: query,
      onchange: null,
      addListener: () => {},
      removeListener: () => {},
      addEventListener: () => {},
      removeEventListener: () => {},
      dispatchEvent: () => false,
    }),
  })
}

/** Sets the fake viewport width; call before rendering. */
export function setViewport(px: number) {
  width = px
  Object.defineProperty(window, 'innerWidth', { configurable: true, writable: true, value: px })
}
