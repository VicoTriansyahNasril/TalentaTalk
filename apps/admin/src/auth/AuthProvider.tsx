import { useQueryClient } from '@tanstack/react-query'
import { type ReactNode, useCallback, useEffect, useMemo, useState } from 'react'
import { AuthContext, type AuthStatus } from './context'
import { LoginError, type Me, loginRequest, logoutRequest, onSessionExpired, refreshSession } from './session'

export function AuthProvider({ children }: { children: ReactNode }) {
  const queryClient = useQueryClient()
  const [status, setStatus] = useState<AuthStatus>('loading')
  const [user, setUser] = useState<Me | null>(null)
  const [notice, setNotice] = useState<string | null>(null)

  useEffect(() => {
    let cancelled = false
    // Restore the session from the HttpOnly refresh cookie.
    refreshSession().then((session) => {
      if (cancelled) return
      setUser(session?.user ?? null)
      setStatus(session ? 'authenticated' : 'anonymous')
    })
    const unsubscribe = onSessionExpired(() => {
      setUser(null)
      setStatus('anonymous')
      setNotice('Sesi berakhir, silakan masuk kembali.')
      queryClient.clear()
    })
    return () => {
      cancelled = true
      unsubscribe()
    }
  }, [queryClient])

  const login = useCallback(async (email: string, password: string) => {
    const result = await loginRequest(email, password)
    if (!result.ok) throw new LoginError(result.error)
    setNotice(null)
    setUser(result.data.user)
    setStatus('authenticated')
  }, [])

  const logout = useCallback(async () => {
    await logoutRequest().catch(() => undefined)
    queryClient.clear()
    setUser(null)
    setStatus('anonymous')
  }, [queryClient])

  const value = useMemo(() => ({ status, user, notice, login, logout }), [status, user, notice, login, logout])
  return <AuthContext value={value}>{children}</AuthContext>
}
