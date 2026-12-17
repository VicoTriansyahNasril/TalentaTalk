import type { ReactNode } from 'react'
import type { RouteObject } from 'react-router'
import { RequireAuth } from '../auth/RequireAuth'
import { LoginPage } from '../features/auth/LoginPage'
import { ExamSetDetailPage } from '../features/materials/ExamSetDetailPage'
import { ExamSetsPage } from '../features/materials/ExamSetsPage'
import { InterviewQuestionsPage } from '../features/materials/InterviewQuestionsPage'
import { PronunciationPage } from '../features/materials/PronunciationPage'
import { TopicsPage } from '../features/materials/TopicsPage'
import { OrganizationsPage } from '../features/organizations/OrganizationsPage'
import { TalentsPage } from '../features/talents/TalentsPage'
import { Dashboard, Layout } from './Layout'

const admins = (page: ReactNode) => <RequireAuth roles={['org_admin', 'platform_admin']}>{page}</RequireAuth>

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
      { path: 'materials/pronunciation', element: admins(<PronunciationPage />) },
      { path: 'materials/exam-sets', element: admins(<ExamSetsPage />) },
      { path: 'materials/exam-sets/:id', element: admins(<ExamSetDetailPage />) },
      { path: 'materials/topics', element: admins(<TopicsPage />) },
      { path: 'materials/interview-questions', element: admins(<InterviewQuestionsPage />) },
    ],
  },
]
