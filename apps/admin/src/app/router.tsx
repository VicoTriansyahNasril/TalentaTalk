import type { RouteObject } from 'react-router'
import { RequireAuth } from '../auth/RequireAuth'
import { LoginPage } from '../features/auth/LoginPage'
import { OrganizationsPage } from '../features/organizations/OrganizationsPage'
import { TalentsPage } from '../features/talents/TalentsPage'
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
    children: [
      { index: true, element: <Dashboard /> },
      {
        path: 'talents',
        element: (
          <RequireAuth roles={['org_admin']}>
            <TalentsPage />
          </RequireAuth>
        ),
      },
      {
        path: 'organizations',
        element: (
          <RequireAuth roles={['platform_admin']}>
            <OrganizationsPage />
          </RequireAuth>
        ),
      },
    ],
  },
]
