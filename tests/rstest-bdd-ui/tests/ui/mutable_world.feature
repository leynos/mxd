Feature: Mutable world async step contract

  Scenario: async mutable world
    Given a mutable world
    When the world records a value
    Then the value is recorded

  Scenario: tokio harness suspends a mutable world
    Given a mutable world
    When the world suspends and then records a value
    Then the value is eleven
