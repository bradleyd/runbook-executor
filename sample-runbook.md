# Restart Payment Service

## Overview

Run this when the payment service is returning 5xx errors and a pod restart
is the suspected fix. Confirm with the payments team that no deploys are
in progress before starting. Expected duration: 10 minutes.

## Prerequisites

Verify you have kubectl access to the payments namespace:

```bash
kubectl auth can-i get pods -n payments
```

## Procedure

Check the current pod status and identify which pods are unhealthy:

```bash
kubectl get pods -n payments -l app=payment-service
```

Drain traffic from the service before restarting to avoid dropped requests:

```bash
curl -X POST https://lb.internal/api/drain \
  -H "Content-Type: application/json" \
  -d '{"service": "payment-service"}'
```

Perform the rolling restart:

```bash
kubectl rollout restart deployment/payment-service -n payments
```

Wait for the rollout to complete and verify all pods are healthy:

```bash
kubectl rollout status deployment/payment-service -n payments
```

Confirm the service is responding correctly:

```bash
curl -sf https://payment-service.internal/health
```

## Rollback

If the restart does not resolve the issue, undo the rollout:

```bash
kubectl rollout undo deployment/payment-service -n payments
```

Re-enable traffic to the service:

```bash
curl -X POST https://lb.internal/api/enable \
  -H "Content-Type: application/json" \
  -d '{"service": "payment-service"}'
```
