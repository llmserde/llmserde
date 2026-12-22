# LLMSerde governance

LLMSerde has **one maintainer**. Each repository lists its owners in
`.github/CODEOWNERS`. See [maintenance procedures](MAINTAINING.md) for the
release process and the checks that need follow-up.

## Roles

- Contributors report issues, submit changes and supply reproducible cases.
- Reviewers may approve changes in their area. Contributors who land several
  substantive changes will be invited to review.
- The maintainer merges changes, makes releases and is accountable for the
  [compatibility policy](COMPATIBILITY_POLICY.md).

## Decisions

Ordinary changes go through pull request review. Changes to public APIs,
the approximation policy, provider contracts or the security model go through
the [RFC process](docs/rfcs/). Describe the problem, the proposal, alternatives
and any change that could break an existing application.

For examples, see the decisions on [opt-in recovery](docs/rfcs/0001-approximations-are-opt-in.md)
and [independent provider fixtures](docs/rfcs/0002-fixtures-come-from-vendors.md).

## Adding maintainers

An existing maintainer proposes a candidate in a public issue. Keep the issue
open for at least seven days. Look for sustained contributions and careful
review of whether tests can actually detect the errors they claim to cover.

## If the project becomes unmaintained

Consider the project unmaintained if a security report goes unanswered for
90 days or an issue goes unanswered for 180 days. The MIT and Apache-2.0
licenses permit a fork. The [conformance corpus](https://github.com/llmserde/llmserde-conformance)
can be used independently of this implementation. Please announce a fork in
an issue so that users can find it.
