import type { RouteObject } from 'react-router'
import { RequireAuth } from '../auth/RequireAuth'
import { LoginPage } from '../features/auth/LoginPage'
import { Dashboard, Layout } from './Layout'

export const routes: RouteObject[] = [
  { path: '/login', element: <LoginPage /> },
  {
    path: '/',
    element: (
      <RequireAuth>
        <Layout />
      </RequireAuth>
    ),
    children: [{ index: true, element: <Dashboard /> }],
  },
]
