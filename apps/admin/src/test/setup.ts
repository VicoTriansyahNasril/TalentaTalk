import '@testing-library/jest-dom/vitest'
import { cleanup, configure } from '@testing-library/react'
import { afterEach } from 'vitest'

// Vitest runs without globals, so Testing Library cannot register its own cleanup.
afterEach(() => cleanup())

// The first render of a route pays for lazy imports and MUI setup; on a loaded machine (parallel
// workers, CI) that exceeds the 1 s default of findBy*/waitFor. Assertions are unchanged.
configure({ asyncUtilTimeout: 5000 })
