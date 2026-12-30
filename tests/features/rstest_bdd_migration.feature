Feature: BDD migration contracts
  Scenario: Yielding steps retain fixture overrides
    When migration work suspends before returning a replacement
    Then migration observes replacement 7

  Scenario: A result fixture succeeds
    Given a world initialized from a result fixture
    When the fallible world is mutated
    Then the fallible world reflects the mutation

  Scenario: A failing result fixture propagates its error
    Given a world initialized from a result fixture
