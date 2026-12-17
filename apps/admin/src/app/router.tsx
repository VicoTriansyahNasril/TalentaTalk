import { createBrowserRouter } from 'react-router'
import { LoginPage } from '../features/auth/LoginPage'
import { AppShell, DashboardPlaceholder } from './AppShell'

export const router = createBrowserRouter([
  { path: '/login', element: <LoginPage /> },
  {
    path: '/',
    element: <AppShell />,
    children: [{ index: true, element: <DashboardPlaceholder /> }],
  },
])
