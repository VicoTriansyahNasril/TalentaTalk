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
import { DashboardPage } from '../features/analytics/DashboardPage'
import { TalentConversationPage } from '../features/talents/TalentConversationPage'
import { TalentExamPage } from '../features/talents/TalentExamPage'
import { TalentProgressPage } from '../features/talents/TalentProgressPage'
import { Layout } from './Layout'

const orgAdmins = (page: ReactNode) => <RequireAuth roles={['org_admin']}>{page}</RequireAuth>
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
      { index: true, element: <DashboardPage /> },
      {
        path: 'talents',
        element: (
          <RequireAuth roles={['org_admin']}>
            <TalentsPage />
          </RequireAuth>
        ),
      },
      { path: 'talents/:id', element: orgAdmins(<TalentProgressPage />) },
      { path: 'talents/:id/exams/:sessionId', element: orgAdmins(<TalentExamPage />) },
      { path: 'talents/:id/conversations/:sessionId', element: orgAdmins(<TalentConversationPage />) },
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
