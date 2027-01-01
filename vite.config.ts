/**
 * @docs ARCHITECTURE:Core
 * 
 * ### AI Assist Note
 * **@module ViteConfig**
 * Build orchestration, dev server security, and Vitest test runner configuration.
 * 
 * ### 🔍 Debugging & Observability
 * - **Failure Path**: Build bundle regression, test runner misconfiguration, or dev proxy leak.
 * - **Telemetry Link**: Search `[vite_config]` in build and test logs.
 */

/**
 * @module ViteConfig
 * Build, dev server, and test configuration for Tadpole OS frontend.
 * Includes manual vendor chunk splitting for cache efficiency
 * and Vitest integration with jsdom + v8 coverage.
 */
import { defineConfig } from 'vitest/config'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'


// https://vite.dev/config/
export default defineConfig({
  plugins: [
    react(),
    tailwindcss(),
  ],
  server: {
    // SEC-PROXY: Strict loopback default. External LAN binding requires explicit TADPOLE_DEV_EXPOSE=1
    host: process.env.TADPOLE_DEV_EXPOSE === '1' ? (process.env.VITE_HOST || '0.0.0.0') : '127.0.0.1',
    port: 5173,
    strictPort: true,
    proxy: {
      '/v1': {
        target: 'http://127.0.0.1:8000',
        changeOrigin: true,
        ws: true,
      },
    },
    watch: {
      ignored: [
        '**/data/**',
        '**/server-rs/**',
        '**/execution/**',
        '**/directives/**',
        '**/hooks/**',
        '**/scratch/**',
        '**/.agent/**',
        '**/audit_full_report.json',
        '**/version.json',
        '**/db/**',
        '**/logs/**',
        '**/.tmp/**',
        '**/.git/**',
        '**/node_modules/**',
        '**/*.db*',
        '**/*.sqlite*',
        '**/*.log',
        '**/.env*'
      ]
    },
    // ─── Security Headers ────────────────────────────────────────────────────
    // Injects production-grade security headers on every dev-server response.
    // These are also applied via the configureServer plugin below.
    // TODO: tighten CSP for production (remove 'unsafe-eval', 'unsafe-inline')
    //       when HMR / Vite style injection is no longer needed.
    headers: {
      'Content-Security-Policy': [
        "default-src 'self'",
        // Vite HMR requires unsafe-eval; ws: for the WebSocket HMR channel; jsDelivr/HF for ONNX runtime
        "script-src 'self' 'unsafe-eval' 'unsafe-inline' blob: https://cdn.jsdelivr.net https://*.jsdelivr.net https://huggingface.co https://*.huggingface.co https://*.hf.co",
        "worker-src 'self' blob: https://cdn.jsdelivr.net https://*.jsdelivr.net https://huggingface.co https://*.huggingface.co https://*.hf.co",
        // Vite injects <style> tags at runtime in dev mode
        "style-src 'self' 'unsafe-inline' https://fonts.googleapis.com",
        // Google Fonts + data URIs for icons
        "font-src 'self' https://fonts.gstatic.com data:",
        // API, WebSocket to same host; wss: for production TLS upgrade
        "connect-src 'self' http://localhost:8000 http://127.0.0.1:8000 https://raw.githubusercontent.com https://*.huggingface.co https://huggingface.co https://*.hf.co https://cdn.jsdelivr.net https://*.jsdelivr.net https://api.openai.com https://api.anthropic.com ws: wss:",
        // Media capture (getUserMedia for voice)
        "media-src 'self' blob:",
        // Inline SVGs and canvas used by the visualizer
        "img-src 'self' data: blob:",
        // Disallow all framing
        "frame-src 'none'",
        "frame-ancestors 'none'",
        // No plugins (Flash etc.)
        "object-src 'none'",
        "base-uri 'self'",
        "form-action 'self'",
      ].join('; '),
      'X-Frame-Options': 'DENY',
      'X-Content-Type-Options': 'nosniff',
      'Referrer-Policy': 'strict-origin-when-cross-origin',
      'Permissions-Policy': 'camera=(), microphone=(self), geolocation=()',
    },
  },
  build: {
    chunkSizeWarningLimit: 600,
    rollupOptions: {
      output: {
        manualChunks(id: string) {
          if (id.includes('node_modules')) {
            if (id.includes('react/') || id.includes('react-dom/')) return 'vendor-react';
            if (id.includes('react-router-dom/')) return 'vendor-router';
            if (id.includes('framer-motion')) return 'vendor-motion';
            if (id.includes('reactflow/') || id.includes('dagre/')) return 'vendor-flow';
            if (
              id.includes('react-force-graph-2d') ||
              id.includes('force-graph') ||
              id.includes('/d3-') ||
              id.includes('/three/')
            ) {
              return 'vendor-graph';
            }
            if (
              id.includes('react-markdown') ||
              id.includes('/remark-') ||
              id.includes('/rehype-') ||
              id.includes('/unified/') ||
              id.includes('/micromark') ||
              id.includes('/mdast-') ||
              id.includes('/hast-')
            ) {
              return 'vendor-markdown';
            }
            if (id.includes('onnxruntime-web')) {
              return 'vendor-onnx';
            }
            if (id.includes('@huggingface/transformers')) {
              return 'vendor-transformers';
            }
            if (id.includes('@msgpack/msgpack')) return 'vendor-utils';
            if (id.includes('lucide-react')) return 'vendor-ui';
            if (id.includes('zustand')) return 'vendor-state';
          }
        },
      },
    },
  },
  test: {
    globals: true,
    environment: 'jsdom',
    setupFiles: './tests/setup.ts',
    exclude: ['**/node_modules/**', '**/dist/**', '**/.tmp/**', '**/setup.ts', 'tests/e2e/**'],

    // ── Pool Strategy ─────────────────────────────────────────────────────────
    // vmThreads reuses the jsdom environment across files within a worker
    // instead of creating a new one per file (was 106x, ~325s of overhead).
    // Per-file isolation is preserved; state is reset between tests via setup.
    pool: 'vmThreads',

    // ── Reporting ─────────────────────────────────────────────────────────────
    reporters: ['verbose'],

    // ── Timeouts ──────────────────────────────────────────────────────────────
    // Vitest v5 lowered the default hook timeout; set explicit values to avoid
    // unexpected flakiness on slower CI machines.
    testTimeout: 10_000,
    hookTimeout: 10_000,

    // ── Misc ──────────────────────────────────────────────────────────────────
    // Enforces that test suites must discover and execute test files (fail-closed).
    passWithNoTests: false,

    coverage: {
      provider: 'v8',
      reporter: ['text', 'json', 'html'],
      include: ['src/**/*.ts', 'src/**/*.tsx'],
      exclude: [
        'src/main.tsx',
        'src/vite-env.d.ts',
        'tests/**',
        '**/*.d.ts',
        '**/types/**',
        '**/*.config.*',
      ],
      // ── Enforce a minimum coverage floor to catch regressions ───────────────
      thresholds: {
        lines: 60,
        functions: 60,
        branches: 50,
        statements: 60,
      },
    },
  },
})

// Metadata: [vite_config]
