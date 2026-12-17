import { startBrowserSdk } from '@opentelemetry/browser-sdk'
import { DocumentLoadInstrumentation } from '@opentelemetry/browser-instrumentation/experimental/document-load'
import { FetchInstrumentation } from '@opentelemetry/browser-instrumentation/experimental/fetch'
import { ZoneContextManager } from '@opentelemetry/context-zone'

export default defineNuxtPlugin(() => {
  // Utvecklingsservern kör utan nginx-proxy/collector – starta bara i byggd app.
  if (import.meta.dev) {
    return
  }

  const sdk = startBrowserSdk({
    serviceName: 'nuxt-app',
    traces: {
      // ZoneContextManager behövs för att föräldrakontext ska följa med över awaits.
      contextManager: new ZoneContextManager(),
      exportConfig: {
        // Samma-origin via nginx → otel-collector (slipper CORS).
        url: `${window.location.origin}/otlp/v1/traces`,
      },
    },
    instrumentations: [
      new DocumentLoadInstrumentation(),
      new FetchInstrumentation({
        // Undvik att spåra själva OTLP-exporten.
        ignoreUrls: [/\/otlp\//],
      }),
    ],
  })

  if (sdk.invalidConfig) {
    console.error('OpenTelemetry: ogiltig konfiguration, browser-SDK startade inte')
  }
})
