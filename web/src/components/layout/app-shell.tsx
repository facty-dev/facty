import { NavLink, Outlet } from "react-router-dom"
import { BellDot, Crosshair, Factory, LayoutDashboard, Moon, Network, Settings2, Sun } from "lucide-react"
import {
  Sidebar, SidebarContent, SidebarFooter, SidebarGroup, SidebarGroupLabel,
  SidebarHeader, SidebarMenu, SidebarMenuBadge, SidebarMenuButton, SidebarMenuItem,
  SidebarProvider, SidebarTrigger,
} from "@/components/ui/sidebar"
import { Badge } from "@/components/ui/badge"
import { Separator } from "@/components/ui/separator"
import { TooltipProvider } from "@/components/ui/tooltip"
import { useOps } from "@/lib/hooks"
import { useTheme } from "@/lib/theme"
import { cn } from "@/lib/utils"

const NAV = [
  { to: "/", label: "Floor", icon: LayoutDashboard },
  { to: "/needs-you", label: "Needs you", icon: BellDot, badge: "0" },
  { to: "/tree", label: "Strategy", icon: Network },
  { to: "/calibration", label: "Calibration", icon: Crosshair },
  { to: "/settings", label: "Settings", icon: Settings2 },
]

function ApiStatus() {
  const { data, isError } = useOps()
  return (
    <Badge
      data-testid="api-status"
      variant={isError ? "destructive" : "secondary"}
      className="font-mono text-xs"
    >
      <span
        className={cn(
          "mr-1.5 inline-block size-1.5 rounded-full",
          isError ? "bg-destructive-foreground" : "bg-emerald-500",
        )}
      />
      {data ? `${data.get.length} read / ${data.post.length} write ops` : "gateway unreachable"}
    </Badge>
  )
}

export function AppShell() {
  const { theme, toggle } = useTheme()

  return (
    <TooltipProvider>
    <SidebarProvider>
      <Sidebar collapsible="icon">
        <SidebarHeader>
          <SidebarMenu>
            <SidebarMenuItem>
              <SidebarMenuButton size="lg" asChild>
                <NavLink to="/">
                  <span className="flex size-8 items-center justify-center rounded-md bg-primary text-primary-foreground">
                    <Factory className="size-4" />
                  </span>
                  <span className="flex flex-col gap-0 leading-none">
                    <span className="font-semibold">Facty</span>
                    <span className="text-xs text-muted-foreground">the floor</span>
                  </span>
                </NavLink>
              </SidebarMenuButton>
            </SidebarMenuItem>
          </SidebarMenu>
        </SidebarHeader>
        <SidebarContent>
          <SidebarGroup>
            <SidebarGroupLabel>Factory</SidebarGroupLabel>
            <SidebarMenu>
              {NAV.map((item) => (
                <SidebarMenuItem key={item.to}>
                  <SidebarMenuButton asChild tooltip={item.label}>
                    <NavLink to={item.to}>
                      <item.icon />
                      <span>{item.label}</span>
                    </NavLink>
                  </SidebarMenuButton>
                  {item.badge ? (
                    <SidebarMenuBadge className="font-mono">{item.badge}</SidebarMenuBadge>
                  ) : null}
                </SidebarMenuItem>
              ))}
            </SidebarMenu>
          </SidebarGroup>
        </SidebarContent>
        <SidebarFooter>
          <p className="px-2 py-1 text-[10px] leading-tight text-muted-foreground">
            Good Old Fashioned AI Software Factory
          </p>
        </SidebarFooter>
      </Sidebar>

      <main className="flex min-h-svh w-full flex-col">
        <header
          role="banner"
          className="sticky top-0 z-10 flex h-14 shrink-0 items-center gap-2 border-b bg-background/95 px-4 backdrop-blur"
        >
          <SidebarTrigger />
          <Separator orientation="vertical" className="h-5" />
          <div className="ml-auto flex items-center gap-3">
            <ApiStatus />
            <button
              type="button"
              onClick={toggle}
              aria-label="Toggle theme"
              className="inline-flex size-8 items-center justify-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground"
            >
              {theme === "dark" ? <Sun className="size-4" /> : <Moon className="size-4" />}
            </button>
          </div>
        </header>
        <div className="flex-1 p-6">
          <Outlet />
        </div>
      </main>
    </SidebarProvider>
    </TooltipProvider>
  )
}
