#!/usr/bin/env bash
# Render Formula/rigorous.rb from the release's macOS archives and push it to the Homebrew tap.

set -euo pipefail

PULL_REQUEST=false
ARGS=()
for arg in "$@"; do
    case "$arg" in
        -h|--help)
            cat <<EOF
submit_build.sh, push (and optionally open a pull request for) the new formula on the Homebrew tap
Usage: ./submit_build.sh [--pull-request] <version>

Run after CD has published the GitHub release. Downloads each macOS
archive from the release, hashes it, renders the formula template and
pushes a branch to the configured tap. With --pull-request, also opens
a pull request against the tap's default branch.

Required env (from .env):
  GITHUB_PERSONAL_ACCESS_TOKEN  GitHub token with \`repo\` scope on the tap
  HOMEBREW_TAP_URL              e.g. https://github.com/douglaslassance/homebrew-douglaslassance-tap.git
EOF
            exit 0
            ;;
        --pull-request) PULL_REQUEST=true ;;
        *) ARGS+=("$arg") ;;
    esac
done

if [[ -f .env ]]; then
    # shellcheck disable=SC1091
    source .env
fi

REPO_NAME="rigorous"
GITHUB_REPO="douglaslassance/${REPO_NAME}"
VERSION="${ARGS[0]:?version required}"

missing=()
[[ -z "${GITHUB_PERSONAL_ACCESS_TOKEN:-}" ]] && missing+=("GITHUB_PERSONAL_ACCESS_TOKEN")
[[ -z "${HOMEBREW_TAP_URL:-}" ]] && missing+=("HOMEBREW_TAP_URL")
if (( ${#missing[@]} )); then
    echo "Error: missing env vars: ${missing[*]}" >&2
    exit 1
fi

TAP_SLUG=$(echo "$HOMEBREW_TAP_URL" \
    | sed -E 's#^https?://[^/]+/##; s#\.git$##')
if [[ ! "$TAP_SLUG" =~ ^[^/]+/[^/]+$ ]]; then
    echo "Error: HOMEBREW_TAP_URL=$HOMEBREW_TAP_URL did not parse as owner/repo." >&2
    exit 1
fi

# Homebrew only ships the macOS builds.
TARGETS=(
    "aarch64-apple-darwin"
    "x86_64-apple-darwin"
)

SCRATCH=$(mktemp -d)
RENDERED=$(mktemp)
WORKTREE=$(mktemp -d)
trap 'rm -rf "$SCRATCH" "$RENDERED" "$WORKTREE"' EXIT

# Placeholders are {{SHA256_<TARGET>}}, the target uppercased with dashes as underscores.
SED_ARGS=("-e" "s|{{VERSION}}|${VERSION}|g")

for target in "${TARGETS[@]}"; do
    archive="${REPO_NAME}-${VERSION}-${target}.tar.gz"
    archive_url="https://github.com/${GITHUB_REPO}/releases/download/${VERSION}/${archive}"
    echo "Hashing ${archive_url}"
    if ! curl -fsSL -o "${SCRATCH}/${archive}" "$archive_url"; then
        echo "Error: could not fetch ${archive_url}. Has CD finished publishing release ${VERSION}?" >&2
        exit 1
    fi
    sha=$(shasum -a 256 "${SCRATCH}/${archive}" | awk '{print $1}')
    placeholder=$(echo "$target" | tr 'a-z-' 'A-Z_')
    SED_ARGS+=("-e" "s|{{SHA256_${placeholder}}}|${sha}|g")
done

TEMPLATE="Formula/${REPO_NAME}.rb.template"
if [[ ! -f "$TEMPLATE" ]]; then
    echo "Error: template ${TEMPLATE} not found." >&2
    exit 1
fi

sed "${SED_ARGS[@]}" "$TEMPLATE" > "$RENDERED"

echo "--- Rendered Formula/${REPO_NAME}.rb ---"
cat "$RENDERED"
echo "----------------------------------------"

# The token goes through insteadOf so it never lands in the clone's .git/config.
git -c "url.https://x-access-token:${GITHUB_PERSONAL_ACCESS_TOKEN}@github.com/.insteadOf=https://github.com/" \
    clone --depth=1 "$HOMEBREW_TAP_URL" "$WORKTREE"

cd "$WORKTREE"
git config user.email "actions@github.com"
git config user.name "github-actions[bot]"

BRANCH="bump-${REPO_NAME}-${VERSION}"
git checkout -b "$BRANCH"

mkdir -p Formula
cp "$RENDERED" "Formula/${REPO_NAME}.rb"
git add "Formula/${REPO_NAME}.rb"

if git diff --cached --quiet; then
    echo "No changes against the tap, the formula is already up to date."
    exit 0
fi

git commit -m "${REPO_NAME} ${VERSION}"
git -c "url.https://x-access-token:${GITHUB_PERSONAL_ACCESS_TOKEN}@github.com/.insteadOf=https://github.com/" \
    push --force origin "$BRANCH"

if [ "$PULL_REQUEST" = true ]; then
    if ! command -v gh >/dev/null 2>&1; then
        echo "Installing gh CLI..."
        if type apt-get >/dev/null 2>&1; then
            sudo apt-get install -y gh
        else
            curl -fsSL https://cli.github.com/install.sh | sh
        fi
    fi

    # A forked tap gets its pull request on the upstream's default branch.
    REPO_INFO=$(GH_TOKEN="$GITHUB_PERSONAL_ACCESS_TOKEN" \
        gh repo view "$TAP_SLUG" --json isFork,parent,defaultBranchRef 2>/dev/null)
    IS_FORK=$(echo "$REPO_INFO" | python3 -c \
        "import json,sys; print(json.load(sys.stdin).get('isFork', False))")

    if [ "$IS_FORK" = "True" ]; then
        PARENT_SLUG=$(echo "$REPO_INFO" | python3 -c \
            "import json,sys; print(json.load(sys.stdin)['parent']['nameWithOwner'])")
        PR_BASE=$(GH_TOKEN="$GITHUB_PERSONAL_ACCESS_TOKEN" \
            gh repo view "$PARENT_SLUG" --json defaultBranchRef -q '.defaultBranchRef.name')
        OWNER=$(echo "$TAP_SLUG" | cut -d/ -f1)
        PR_REPO="$PARENT_SLUG"
        PR_HEAD="${OWNER}:${BRANCH}"
        echo "Tap is a fork, the pull request targets ${PARENT_SLUG}:${PR_BASE}."
    else
        PR_BASE=$(echo "$REPO_INFO" | python3 -c \
            "import json,sys; print(json.load(sys.stdin)['defaultBranchRef']['name'])")
        PR_REPO="$TAP_SLUG"
        PR_HEAD="$BRANCH"
        echo "Tap is not a fork, the pull request targets ${TAP_SLUG}:${PR_BASE}."
    fi

    GH_TOKEN="$GITHUB_PERSONAL_ACCESS_TOKEN" gh pr create \
        --repo "$PR_REPO" \
        --head "$PR_HEAD" \
        --base "$PR_BASE" \
        --title "${REPO_NAME} ${VERSION}" \
        --body "Automated bump from the \`${REPO_NAME}\` ${VERSION} release. GitHub release: https://github.com/${GITHUB_REPO}/releases/tag/${VERSION}" \
        || echo "A pull request may already exist for ${BRANCH}, skipping."
fi

echo "Submission complete."
