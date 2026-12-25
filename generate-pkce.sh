
#!/bin/bash

set -e

# Generate PKCE Code Verifier
VERIFIER=$(openssl rand -base64 32 | tr -d '=+/' | cut -c1-43)

# Generate PKCE Code Challenge (S256)
CHALLENGE=$(printf '%s' "$VERIFIER" \
  | openssl dgst -sha256 -binary \
  | openssl base64 -A \
  | tr '+/' '-_' \
  | tr -d '=')

echo ""
echo "========== PKCE GENERATED =========="
echo ""
echo "CODE VERIFIER:"
echo "$VERIFIER"
echo ""
echo "CODE CHALLENGE:"
echo "$CHALLENGE"
echo ""
echo "===================================="
