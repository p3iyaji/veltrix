<script setup lang="ts">
// Component gallery for design review (E09-02), at #/design in dev builds only. It follows the
// OS theme like the app: switch the system appearance to review the other mode.
import { ref } from "vue";
import { toast } from "vue-sonner";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import {
  Breadcrumb,
  BreadcrumbItem,
  BreadcrumbLink,
  BreadcrumbList,
  BreadcrumbPage,
  BreadcrumbSeparator,
} from "@/components/ui/breadcrumb";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
} from "@/components/ui/command";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
  SheetTrigger,
} from "@/components/ui/sheet";
import { Skeleton } from "@/components/ui/skeleton";
import { Switch } from "@/components/ui/switch";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { stories } from "./stories";

// Class names are written out in full so Tailwind finds them.
const surfaces = [
  { name: "sunken", class: "bg-sunken" },
  { name: "base", class: "bg-background" },
  { name: "raised", class: "bg-raised" },
  { name: "control", class: "bg-control" },
  { name: "selected", class: "bg-selected" },
];
const statuses = [
  { name: "success", class: "bg-success-bg text-success", dot: "bg-success-solid" },
  { name: "danger", class: "bg-danger-bg text-danger", dot: "bg-danger-solid" },
  { name: "warning", class: "bg-warning-bg text-warning", dot: "bg-warning-solid" },
  { name: "neutral", class: "bg-neutral-bg text-neutral", dot: "bg-neutral-solid" },
  { name: "info", class: "bg-info-bg text-info", dot: "bg-info-solid" },
  { name: "progress", class: "bg-progress-bg text-progress", dot: "bg-progress-solid" },
];
const env = ref("staging");
const deviceAuth = ref(true);
</script>

<template>
  <main class="mx-auto flex max-w-5xl flex-col gap-12 p-8">
    <header class="flex flex-col gap-2">
      <h1 class="text-2xl">
        Design system
      </h1>
      <p class="text-fg-secondary">
        Tokens and base components (UX §12). Switch the OS appearance to see the other mode.
      </p>
    </header>

    <section class="flex flex-col gap-6">
      <h2 class="text-lg">
        VELTRIX components
      </h2>
      <section
        v-for="story in stories"
        :key="story.name"
        :aria-label="story.name"
        class="flex flex-col gap-3"
      >
        <h3 class="font-mono text-md text-fg-secondary">
          {{ story.name }}
        </h3>
        <component :is="story.component" />
      </section>
    </section>

    <section class="flex flex-col gap-4">
      <h2 class="text-lg">
        Surfaces
      </h2>
      <div class="grid grid-cols-5 gap-3">
        <div
          v-for="s in surfaces"
          :key="s.name"
          :class="s.class"
          class="flex h-24 flex-col justify-end rounded-lg border p-3"
        >
          <span class="font-medium">{{ s.name }}</span>
          <span class="text-fg-secondary">Secondary text</span>
          <code class="text-sm">a1b2c3d4</code>
        </div>
      </div>
    </section>

    <section class="flex flex-col gap-4">
      <h2 class="text-lg">
        Status
      </h2>
      <div class="flex flex-wrap gap-3">
        <span
          v-for="s in statuses"
          :key="s.name"
          :class="s.class"
          class="inline-flex items-center gap-2 rounded-sm px-2 py-1 text-sm font-medium"
        >
          <span
            :class="s.dot"
            class="size-2 rounded-full"
          />{{ s.name }}
        </span>
      </div>
    </section>

    <section class="flex flex-col gap-4">
      <h2 class="text-lg">
        Environments
      </h2>
      <div class="flex flex-wrap items-center gap-3">
        <span class="border-env-local-border text-env-local rounded-sm border px-2 py-1 text-sm">local</span>
        <span class="border-env-staging-border text-env-staging rounded-sm border px-2 py-1 text-sm">staging</span>
        <span class="border-env-production-border bg-env-production-bg text-env-production rounded-sm border px-2 py-1 text-sm">production</span>
        <Button variant="production">
          Approve release to production
        </Button>
      </div>
    </section>

    <section class="flex flex-col gap-4">
      <h2 class="text-lg">
        Type
      </h2>
      <p class="font-heading text-display">
        Build. Test. Ship.
      </p>
      <p class="text-base">
        Body 16 — Inter for the interface.
      </p>
      <p>Body 14 — the default size.</p>
      <p class="text-sm text-fg-secondary">
        Meta 13 — labels and secondary text.
      </p>
      <p class="text-xs text-fg-secondary">
        Small 12 — timestamps.
      </p>
      <code>registry.example.com/app@sha256:9f86d081</code>
      <a
        href="#/design"
        class="text-link underline-offset-4 hover:underline"
      >A link</a>
    </section>

    <section class="flex flex-col gap-4">
      <h2 class="text-lg">
        Buttons and badges
      </h2>
      <div class="flex flex-wrap items-center gap-3">
        <Button>Deploy</Button>
        <Button variant="secondary">
          Cancel
        </Button>
        <Button variant="outline">
          Outline
        </Button>
        <Button variant="ghost">
          Ghost
        </Button>
        <Button variant="destructive">
          Delete project
        </Button>
        <Button variant="link">
          Learn more
        </Button>
        <Button disabled>
          Disabled
        </Button>
      </div>
      <div class="flex flex-wrap items-center gap-3">
        <Badge>Default</Badge>
        <Badge variant="secondary">
          Secondary
        </Badge>
        <Badge variant="outline">
          Outline
        </Badge>
        <Badge variant="destructive">
          Failed
        </Badge>
      </div>
    </section>

    <section class="flex flex-col gap-4">
      <h2 class="text-lg">
        Form controls
      </h2>
      <div class="grid max-w-md gap-4">
        <label class="grid gap-1.5">
          <span class="text-sm font-medium">Project name</span>
          <Input placeholder="my-app" />
        </label>
        <Select v-model="env">
          <SelectTrigger
            class="w-48"
            aria-label="Environment"
          >
            <SelectValue placeholder="Environment" />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="local">
              local
            </SelectItem>
            <SelectItem value="staging">
              staging
            </SelectItem>
            <SelectItem value="production">
              production
            </SelectItem>
          </SelectContent>
        </Select>
        <label class="flex items-center gap-2">
          <Checkbox default-value />
          <span>Run tests before deploying</span>
        </label>
        <RadioGroup
          default-value="guided"
          aria-label="Mode"
        >
          <label class="flex items-center gap-2"><RadioGroupItem value="guided" /> Guided</label>
          <label class="flex items-center gap-2"><RadioGroupItem value="advanced" /> Advanced</label>
        </RadioGroup>
        <label class="flex items-center gap-2">
          <Switch v-model="deviceAuth" />
          <span>Device authentication</span>
        </label>
      </div>
    </section>

    <section class="flex flex-col gap-4">
      <h2 class="text-lg">
        Navigation and data
      </h2>
      <Breadcrumb>
        <BreadcrumbList>
          <BreadcrumbItem>
            <BreadcrumbLink href="#/design">
              Projects
            </BreadcrumbLink>
          </BreadcrumbItem>
          <BreadcrumbSeparator />
          <BreadcrumbItem><BreadcrumbPage>my-app</BreadcrumbPage></BreadcrumbItem>
        </BreadcrumbList>
      </Breadcrumb>
      <Tabs
        default-value="runs"
        class="max-w-md"
      >
        <TabsList>
          <TabsTrigger value="runs">
            Runs
          </TabsTrigger>
          <TabsTrigger value="deployments">
            Deployments
          </TabsTrigger>
        </TabsList>
        <TabsContent value="runs">
          Recent runs appear here.
        </TabsContent>
        <TabsContent value="deployments">
          Recent deployments appear here.
        </TabsContent>
      </Tabs>
      <Table>
        <TableHeader>
          <TableRow>
            <TableHead>Release</TableHead>
            <TableHead>Commit</TableHead>
            <TableHead>Environment</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          <TableRow>
            <TableCell>v1.4.0</TableCell>
            <TableCell><code>a1b2c3d4</code></TableCell>
            <TableCell>staging</TableCell>
          </TableRow>
          <TableRow data-state="selected">
            <TableCell>v1.3.2</TableCell>
            <TableCell><code>9f86d081</code></TableCell>
            <TableCell>production</TableCell>
          </TableRow>
        </TableBody>
      </Table>
      <div class="flex gap-3">
        <Skeleton class="h-10 w-40" />
        <Skeleton class="h-10 w-64" />
      </div>
    </section>

    <section class="flex flex-col gap-4">
      <h2 class="text-lg">
        Feedback and overlays
      </h2>
      <Alert>
        <AlertTitle>Engine updated</AlertTitle>
        <AlertDescription>Restart VELTRIX to use the new engine.</AlertDescription>
      </Alert>
      <Alert variant="destructive">
        <AlertTitle>Deployment failed</AlertTitle>
        <AlertDescription>The health check at /healthz returned 503.</AlertDescription>
      </Alert>
      <div class="flex flex-wrap gap-3">
        <Dialog>
          <DialogTrigger as-child>
            <Button variant="secondary">
              Dialog
            </Button>
          </DialogTrigger>
          <DialogContent>
            <DialogHeader>
              <DialogTitle>Rename project</DialogTitle>
              <DialogDescription>The folder on disk keeps its name.</DialogDescription>
            </DialogHeader>
            <Input aria-label="New name" />
            <DialogFooter>
              <Button>Rename</Button>
            </DialogFooter>
          </DialogContent>
        </Dialog>
        <Sheet>
          <SheetTrigger as-child>
            <Button variant="secondary">
              Sheet
            </Button>
          </SheetTrigger>
          <SheetContent>
            <SheetHeader>
              <SheetTitle>Jobs</SheetTitle>
              <SheetDescription>Running and recent jobs.</SheetDescription>
            </SheetHeader>
          </SheetContent>
        </Sheet>
        <Popover>
          <PopoverTrigger as-child>
            <Button variant="secondary">
              Popover
            </Button>
          </PopoverTrigger>
          <PopoverContent>Fingerprint SHA256:9f86d081…</PopoverContent>
        </Popover>
        <Tooltip>
          <TooltipTrigger as-child>
            <Button variant="secondary">
              Tooltip
            </Button>
          </TooltipTrigger>
          <TooltipContent>Copies the full value</TooltipContent>
        </Tooltip>
        <Button
          variant="secondary"
          @click="toast.success('Deployed v1.4.0 to staging')"
        >
          Toast
        </Button>
      </div>
      <Command class="max-w-md border">
        <CommandInput
          placeholder="Type a command…"
          :auto-focus="false"
        />
        <CommandList>
          <CommandEmpty>No results.</CommandEmpty>
          <CommandGroup heading="Actions">
            <CommandItem value="run">
              Run pipeline
            </CommandItem>
            <CommandItem value="deploy">
              Deploy to staging
            </CommandItem>
          </CommandGroup>
        </CommandList>
      </Command>
    </section>
  </main>
</template>
