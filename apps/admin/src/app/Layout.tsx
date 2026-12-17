import AssignmentIcon from '@mui/icons-material/Assignment'
import DashboardIcon from '@mui/icons-material/Dashboard'
import ForumIcon from '@mui/icons-material/Forum'
import GroupsIcon from '@mui/icons-material/Groups'
import LogoutIcon from '@mui/icons-material/Logout'
import MenuIcon from '@mui/icons-material/Menu'
import PeopleIcon from '@mui/icons-material/People'
import QuestionAnswerIcon from '@mui/icons-material/QuestionAnswer'
import RecordVoiceOverIcon from '@mui/icons-material/RecordVoiceOver'
import AppBar from '@mui/material/AppBar'
import Box from '@mui/material/Box'
import Button from '@mui/material/Button'
import Container from '@mui/material/Container'
import Drawer from '@mui/material/Drawer'
import IconButton from '@mui/material/IconButton'
import List from '@mui/material/List'
import ListItemButton from '@mui/material/ListItemButton'
import ListItemIcon from '@mui/material/ListItemIcon'
import ListItemText from '@mui/material/ListItemText'
import Toolbar from '@mui/material/Toolbar'
import Typography from '@mui/material/Typography'
import { useTheme } from '@mui/material/styles'
import useMediaQuery from '@mui/material/useMediaQuery'
import { type ReactNode, useState } from 'react'
import { NavLink, Outlet } from 'react-router'
import { useAuth } from '../auth/context'
import type { Role } from '../auth/session'
import { HealthIndicator } from '../features/system/HealthIndicator'

const DRAWER_WIDTH = 232

const ADMINS: Role[] = ['org_admin', 'platform_admin']

const NAV: { to: string; label: string; icon: ReactNode; roles?: Role[] }[] = [
  { to: '/', label: 'Dashboard', icon: <DashboardIcon /> },
  { to: '/talents', label: 'Talenta', icon: <PeopleIcon />, roles: ['org_admin'] },
  { to: '/organizations', label: 'Organisasi', icon: <GroupsIcon />, roles: ['platform_admin'] },
  { to: '/materials/pronunciation', label: 'Materi Pengucapan', icon: <RecordVoiceOverIcon />, roles: ADMINS },
  { to: '/materials/exam-sets', label: 'Set Ujian', icon: <AssignmentIcon />, roles: ADMINS },
  { to: '/materials/topics', label: 'Topik Percakapan', icon: <ForumIcon />, roles: ADMINS },
  { to: '/materials/interview-questions', label: 'Pertanyaan Wawancara', icon: <QuestionAnswerIcon />, roles: ADMINS },
]

export function Layout() {
  const { user, logout } = useAuth()
  const theme = useTheme()
  // Phones and small tablets get a temporary drawer behind a menu button.
  const desktop = useMediaQuery(theme.breakpoints.up('md'))
  const [open, setOpen] = useState(false)
  const items = NAV.filter((n) => !n.roles || (user && n.roles.includes(user.role)))
  const nav = (
    <List component="nav" aria-label="Navigasi utama">
      {items.map((item) => (
        <ListItemButton
          key={item.to}
          component={NavLink}
          to={item.to}
          end={item.to === '/'}
          onClick={() => setOpen(false)}
        >
          <ListItemIcon>{item.icon}</ListItemIcon>
          <ListItemText primary={item.label} />
        </ListItemButton>
      ))}
    </List>
  )
  return (
    <Box sx={{ display: 'flex', minHeight: '100vh' }}>
      <AppBar position="fixed" elevation={0} sx={{ zIndex: (t) => t.zIndex.drawer + 1 }}>
        <Toolbar sx={{ gap: { xs: 1, sm: 2 } }}>
          {!desktop && (
            <IconButton color="inherit" edge="start" aria-label="Buka navigasi" onClick={() => setOpen((o) => !o)}>
              <MenuIcon />
            </IconButton>
          )}
          <Typography variant="h6" noWrap sx={{ flexGrow: 1, minWidth: 0 }}>
            TalentaTalk<Box component="span" sx={{ display: { xs: 'none', sm: 'inline' } }}> Admin</Box>
          </Typography>
          <HealthIndicator />
          <Typography variant="body2" noWrap sx={{ display: { xs: 'none', md: 'block' }, maxWidth: 280 }}>
            {user?.name}
            {user?.organization ? ` · ${user.organization.name}` : ''}
          </Typography>
          {desktop ? (
            <Button color="inherit" startIcon={<LogoutIcon />} onClick={() => void logout()}>
              Keluar
            </Button>
          ) : (
            <IconButton color="inherit" edge="end" aria-label="Keluar" onClick={() => void logout()}>
              <LogoutIcon />
            </IconButton>
          )}
        </Toolbar>
      </AppBar>
      {desktop ? (
        <Drawer
          variant="permanent"
          sx={{ width: DRAWER_WIDTH, flexShrink: 0, '& .MuiDrawer-paper': { width: DRAWER_WIDTH } }}
        >
          <Toolbar />
          {nav}
        </Drawer>
      ) : (
        <Drawer
          variant="temporary"
          open={open}
          onClose={() => setOpen(false)}
          ModalProps={{ keepMounted: true }}
          sx={{ '& .MuiDrawer-paper': { width: DRAWER_WIDTH, maxWidth: '85vw' } }}
        >
          <Toolbar />
          {nav}
        </Drawer>
      )}
      <Box component="main" sx={{ flexGrow: 1, minWidth: 0 }}>
        <Toolbar />
        <Container sx={{ py: { xs: 2, sm: 4 }, px: { xs: 2, sm: 3 } }}>
          <Outlet />
        </Container>
      </Box>
    </Box>
  )
}

export function Dashboard() {
  const { user } = useAuth()
  return (
    <Box>
      <Typography variant="h5" component="h1" gutterBottom>
        Halo, {user?.name}
      </Typography>
      <Typography color="text.secondary">Dashboard analitik akan dibangun di tahap M6.</Typography>
    </Box>
  )
}
