import AppBar from '@mui/material/AppBar'
import Box from '@mui/material/Box'
import Container from '@mui/material/Container'
import Toolbar from '@mui/material/Toolbar'
import Typography from '@mui/material/Typography'
import { Outlet } from 'react-router'
import { HealthIndicator } from '../features/system/HealthIndicator'

export function AppShell() {
  return (
    <Box sx={{ minHeight: '100vh' }}>
      <AppBar position="sticky" elevation={0}>
        <Toolbar sx={{ gap: 2 }}>
          <Typography variant="h6" sx={{ flexGrow: 1 }}>
            TalentaTalk Admin
          </Typography>
          <HealthIndicator />
        </Toolbar>
      </AppBar>
      <Container sx={{ py: 4 }}>
        <Outlet />
      </Container>
    </Box>
  )
}

export function DashboardPlaceholder() {
  return (
    <Typography color="text.secondary">
      Dashboard analitik akan dibangun di tahap M6. Mulai dari halaman login.
    </Typography>
  )
}
