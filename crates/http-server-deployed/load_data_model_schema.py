#!/usr/bin/env python3
"""
Load Parquet Files into ClickHouse with data_model.rs Schema

This script loads parquet files into ClickHouse using the EXACT schema
defined in src/namespace_graph/data_model.rs.

Usage:
    python3 load_data_model_schema.py [--parquet-dir PATH]
"""

import argparse
import json
import os
from typing import Dict, List, Optional
import urllib.request
import urllib.error
import pyarrow.parquet as pq
import pandas as pd


# Schema mapping from data_model.rs
NODE_TABLES = {
    'gl_group': {
        'parquet_file': 'groups.parquet',
        'primary_key': 'group_id',
        'columns': [
            ('group_id', 'Int64', False),
            ('full_path', 'String', True),
            ('parent_id', 'Int64', True),
            ('root_namespace_id', 'Int64', False),
            ('name', 'String', True),
            ('visibility_level', 'String', True),
            ('description', 'String', True),
            ('created_at', 'DateTime', True),
            ('updated_at', 'DateTime', True),
        ]
    },
    'gl_project': {
        'parquet_file': 'projects.parquet',
        'primary_key': 'id',
        'columns': [
            ('id', 'Int64', False),
            ('name', 'String', True),
            ('full_path', 'String', True),
            ('description', 'String', True),
            ('visibility_level', 'String', True),
            ('created_at', 'DateTime', True),
            ('updated_at', 'DateTime', True),
            ('namespace_id', 'Int64', False),
        ]
    },
    'gl_branch': {
        'parquet_file': 'branches.parquet',
        'primary_key': 'id',
        'columns': [
            ('id', 'Int64', False),
            ('project_id', 'Int64', False),
            ('project_full_path', 'String', True),
            ('name', 'String', False),
            ('head_sha', 'String', True),
        ]
    },
    'gl_user': {
        'parquet_file': 'users.parquet',
        'primary_key': 'id',
        'columns': [
            ('id', 'Int64', False),
            ('username', 'String', True),
            ('name', 'String', True),
            ('state', 'String', True),
            ('email', 'String', True),
            ('created_at', 'DateTime', True),
            ('updated_at', 'DateTime', True),
        ]
    },
    'gl_issue': {
        'parquet_file': 'issues.parquet',
        'primary_key': 'id',
        'columns': [
            ('id', 'Int64', False),
            ('iid', 'Int64', False),
            ('title', 'String', True),
            ('state_id', 'String', False),
            ('project_id', 'Int64', False),
            ('project_full_path', 'String', True),
            ('author_id', 'Int64', True),
            ('created_at', 'DateTime', True),
            ('updated_at', 'DateTime', True),
            ('closed_at', 'DateTime', True),
        ]
    },
    'gl_issue_description': {
        'parquet_file': 'issue_descriptions.parquet',
        'primary_key': 'issue_id',
        'columns': [
            ('issue_id', 'Int64', False),
            ('description', 'String', True),
            ('updated_at', 'DateTime', True),
        ]
    },
    'gl_mr': {
        'parquet_file': 'merge_requests.parquet',
        'primary_key': 'id',
        'columns': [
            ('id', 'Int64', False),
            ('iid', 'Int64', False),
            ('title', 'String', True),
            ('state_id', 'String', False),
            ('target_project_id', 'Int64', False),
            ('project_full_path', 'String', True),
            ('source_project_id', 'Int64', True),
            ('author_id', 'Int64', True),
            ('created_at', 'DateTime', True),
            ('updated_at', 'DateTime', True),
            ('merged_at', 'DateTime', True),
        ]
    },
    'gl_mr_description': {
        'parquet_file': 'mr_descriptions.parquet',
        'primary_key': 'merge_request_id',
        'columns': [
            ('merge_request_id', 'Int64', False),
            ('description', 'String', True),
            ('updated_at', 'DateTime', True),
        ]
    },
    'gl_epic': {
        'parquet_file': 'epics.parquet',
        'primary_key': 'id',
        'columns': [
            ('id', 'Int64', False),
            ('iid', 'Int64', False),
            ('title', 'String', True),
            ('state_id', 'String', False),
            ('group_id', 'Int64', False),
            ('group_full_path', 'String', True),
            ('author_id', 'Int64', True),
            ('assignee_id', 'Int64', True),
            ('confidential', 'UInt8', False),  # boolean -> UInt8
            ('color', 'String', True),
            ('start_date', 'String', True),
            ('end_date', 'String', True),
            ('created_at', 'DateTime', True),
            ('updated_at', 'DateTime', True),
            ('closed_at', 'DateTime', True),
        ]
    },
    'gl_epic_description': {
        'parquet_file': 'epic_descriptions.parquet',
        'primary_key': 'epic_id',
        'columns': [
            ('epic_id', 'Int64', False),
            ('description', 'String', True),
            ('updated_at', 'DateTime', True),
        ]
    },
    'gl_issue_note': {
        'parquet_file': 'issue_notes.parquet',
        'primary_key': 'id',
        'columns': [
            ('id', 'Int64', False),
            ('note', 'String', True),
            ('noteable_id', 'Int64', False),
            ('author_id', 'Int64', True),
            ('system', 'UInt8', False),
            ('internal', 'UInt8', False),
            ('created_at', 'DateTime', True),
            ('updated_at', 'DateTime', True),
        ]
    },
    'gl_mr_note': {
        'parquet_file': 'mr_notes.parquet',
        'primary_key': 'id',
        'columns': [
            ('id', 'Int64', False),
            ('note', 'String', True),
            ('noteable_id', 'Int64', False),
            ('author_id', 'Int64', True),
            ('system', 'UInt8', False),
            ('internal', 'UInt8', False),
            ('created_at', 'DateTime', True),
            ('updated_at', 'DateTime', True),
        ]
    },
    'gl_ci_pipeline': {
        'parquet_file': 'ci_pipelines.parquet',
        'primary_key': 'id',
        'columns': [
            ('id', 'Int64', False),
            ('partition_id', 'Int64', False),
            ('project_id', 'Int64', False),
            ('project_full_path', 'String', True),
            ('status', 'String', True),
            ('source', 'String', True),
            ('config_source', 'String', True),
            ('user_id', 'Int64', True),
            ('ref', 'String', True),
            ('sha', 'String', True),
            ('before_sha', 'String', True),
            ('duration', 'Int64', True),
            ('tag', 'UInt8', True),
            ('yaml_errors', 'String', True),
            ('started_at', 'DateTime', True),
            ('finished_at', 'DateTime', True),
            ('created_at', 'DateTime', True),
            ('updated_at', 'DateTime', True),
            ('iid', 'Int64', True),
            ('merge_request_id', 'Int64', True),
            ('pipeline_schedule_id', 'Int64', True),
            ('metadata_name', 'String', True),
            ('auto_cancel_on_new_commit', 'String', True),
            ('auto_cancel_on_job_failure', 'String', True),
        ]
    },
    'gl_ci_stage': {
        'parquet_file': 'ci_stages.parquet',
        'primary_key': 'id',
        'columns': [
            ('id', 'Int64', False),
            ('partition_id', 'Int64', False),
            ('pipeline_id', 'Int64', False),
            ('pipeline_partition_id', 'Int64', False),
            ('project_id', 'Int64', False),
            ('name', 'String', True),
            ('status', 'String', True),
            ('position', 'Int64', True),
            ('created_at', 'DateTime', True),
            ('updated_at', 'DateTime', True),
        ]
    },
    'gl_ci_job': {
        'parquet_file': 'ci_jobs.parquet',
        'primary_key': 'id',
        'columns': [
            ('id', 'Int64', False),
            ('partition_id', 'Int64', False),
            ('pipeline_id', 'Int64', False),
            ('pipeline_partition_id', 'Int64', False),
            ('stage_id', 'Int64', True),
            ('stage_partition_id', 'Int64', True),
            ('project_id', 'Int64', False),
            ('project_full_path', 'String', True),
            ('name', 'String', True),
            ('status', 'String', True),
            ('allow_failure', 'UInt8', True),
            ('execution_condition', 'String', True),
            ('queued_at', 'DateTime', True),
            ('started_at', 'DateTime', True),
            ('finished_at', 'DateTime', True),
            ('erased_at', 'DateTime', True),
            ('retried', 'UInt8', True),
            ('failure_reason', 'String', True),
            ('scheduled_at', 'DateTime', True),
            ('user_id', 'Int64', True),
            ('runner_id', 'Int64', True),
            ('auto_canceled_by_id', 'Int64', True),
        ]
    },
    'gl_ci_pipeline_variable': {
        'parquet_file': 'ci_pipeline_variables.parquet',
        'primary_key': 'id',
        'columns': [
            ('id', 'Int64', False),
            ('pipeline_id', 'Int64', False),
            ('pipeline_partition_id', 'Int64', False),
            ('project_id', 'Int64', False),
            ('key', 'String', False),
            ('value', 'String', True),
            ('raw', 'UInt8', True),
            ('variable_type', 'String', True),
        ]
    },
    'gl_ci_runner': {
        'parquet_file': 'ci_runners.parquet',
        'primary_key': 'id',
        'columns': [
            ('id', 'Int64', False),
            ('runner_type', 'String', True),
            ('access_level', 'String', True),
            ('creation_state', 'String', True),
            ('registration_type', 'String', True),
            ('active', 'UInt8', True),
            ('run_untagged', 'UInt8', True),
            ('locked', 'UInt8', True),
            ('name', 'String', True),
            ('description', 'String', True),
            ('maintainer_note', 'String', True),
            ('maximum_timeout', 'Int64', True),
            ('creator_id', 'Int64', True),
            ('organization_id', 'Int64', True),
            ('created_at', 'DateTime', True),
            ('updated_at', 'DateTime', True),
            ('contacted_at', 'DateTime', True),
            ('token_expires_at', 'DateTime', True),
        ]
    },
    'gl_ci_runner_machine': {
        'parquet_file': 'ci_runner_machines.parquet',
        'primary_key': 'id',
        'columns': [
            ('id', 'Int64', False),
            ('runner_id', 'Int64', False),
            ('runner_type', 'String', True),
            ('executor_type', 'String', True),
            ('creation_state', 'String', True),
            ('system_xid', 'String', False),
            ('platform', 'String', True),
            ('architecture', 'String', True),
            ('revision', 'String', True),
            ('ip_address', 'String', True),
            ('version', 'String', True),
            ('created_at', 'DateTime', True),
            ('updated_at', 'DateTime', True),
            ('contacted_at', 'DateTime', True),
            ('organization_id', 'Int64', True),
        ]
    },
    'gl_vulnerability': {
        'parquet_file': 'vulnerabilities.parquet',
        'primary_key': 'id',
        'columns': [
            ('id', 'Int64', False),
            ('project_id', 'Int64', False),
            ('title', 'String', True),
            ('severity', 'String', True),
            ('state', 'String', True),
            ('report_type', 'String', True),
            ('author_id', 'Int64', True),
            ('resolved_by_id', 'Int64', True),
            ('confirmed_by_id', 'Int64', True),
            ('dismissed_by_id', 'Int64', True),
            ('finding_id', 'Int64', True),
            ('severity_overridden', 'UInt8', True),
            ('resolved_on_default_branch', 'UInt8', True),
            ('present_on_default_branch', 'UInt8', True),
            ('auto_resolved', 'UInt8', True),
            ('created_at', 'DateTime', True),
            ('updated_at', 'DateTime', True),
            ('detected_at', 'DateTime', True),
            ('resolved_at', 'DateTime', True),
            ('dismissed_at', 'DateTime', True),
        ]
    },
    'gl_vulnerability_finding': {
        'parquet_file': 'vulnerability_findings.parquet',
        'primary_key': 'id',
        'columns': [
            ('id', 'Int64', False),
            ('project_id', 'Int64', False),
            ('vulnerability_id', 'Int64', True),
            ('scanner_id', 'Int64', True),
            ('primary_identifier_id', 'Int64', True),
            ('severity', 'String', True),
            ('report_type', 'String', True),
            ('detection_method', 'String', True),
            ('uuid', 'String', True),
            ('name', 'String', True),
            ('description', 'String', True),
            ('solution', 'String', True),
            ('cve', 'String', True),
            ('initial_pipeline_id', 'Int64', True),
            ('latest_pipeline_id', 'Int64', True),
            ('created_at', 'DateTime', True),
            ('updated_at', 'DateTime', True),
            ('detected_at', 'DateTime', True),
        ]
    },
    'gl_vulnerability_scanner': {
        'parquet_file': 'vulnerability_scanners.parquet',
        'primary_key': 'id',
        'columns': [
            ('id', 'Int64', False),
            ('project_id', 'Int64', False),
            ('external_id', 'String', False),
            ('name', 'String', False),
            ('vendor', 'String', True),
            ('created_at', 'DateTime', True),
            ('updated_at', 'DateTime', True),
        ]
    },
    'gl_vulnerability_identifier': {
        'parquet_file': 'vulnerability_identifiers.parquet',
        'primary_key': 'id',
        'columns': [
            ('id', 'Int64', False),
            ('project_id', 'Int64', False),
            ('external_type', 'String', False),
            ('external_id', 'String', False),
            ('name', 'String', True),
            ('url', 'String', True),
            ('created_at', 'DateTime', True),
            ('updated_at', 'DateTime', True),
        ]
    },
    'gl_vulnerability_feedback': {
        'parquet_file': 'vulnerability_feedback.parquet',
        'primary_key': 'id',
        'columns': [
            ('id', 'Int64', False),
            ('project_id', 'Int64', False),
            ('author_id', 'Int64', True),
            ('pipeline_id', 'Int64', True),
            ('issue_id', 'Int64', True),
            ('merge_request_id', 'Int64', True),
            ('feedback_type', 'String', True),
            ('category', 'String', True),
            ('dismissal_reason', 'String', True),
            ('comment', 'String', True),
            ('comment_timestamp', 'DateTime', True),
            ('finding_uuid', 'String', True),
            ('created_at', 'DateTime', True),
            ('updated_at', 'DateTime', True),
        ]
    },
}

# Relationship tables from data_model.rs
# Format: (relationship_name, parquet_pattern, from_table, to_table, extra_columns)
RELATIONSHIP_TABLES = [
    ('PARENT_GROUP', 'gl_group_to_gl_group_relationships.parquet', 'gl_group', 'gl_group', []),
    ('PROJECT_TO_GROUP', 'gl_project_to_gl_group_relationships.parquet', 'gl_project', 'gl_group', []),
    ('PROJECT_MEMBER', 'gl_user_to_gl_project_relationships.parquet', 'gl_user', 'gl_project', [
        ('access_level', 'String', False),
        ('created_at', 'DateTime', True),
        ('expires_at', 'DateTime', True),
        ('state', 'String', True),
    ]),
    ('GROUP_MEMBER', 'gl_user_to_gl_group_relationships.parquet', 'gl_user', 'gl_group', [
        ('access_level', 'String', False),
        ('created_at', 'DateTime', True),
        ('expires_at', 'DateTime', True),
        ('state', 'String', True),
    ]),
    ('AUTHORED_ISSUE', 'AUTHORED_ISSUE_gl_user_to_gl_issue.parquet', 'gl_user', 'gl_issue', []),
    ('ASSIGNED_TO_ISSUE', 'ASSIGNED_TO_ISSUE_gl_user_to_gl_issue.parquet', 'gl_user', 'gl_issue', []),
    ('AUTHORED_MR', 'AUTHORED_MR_gl_user_to_gl_mr.parquet', 'gl_user', 'gl_mr', []),
    ('ASSIGNED_TO_MR', 'ASSIGNED_TO_MR_gl_user_to_gl_mr.parquet', 'gl_user', 'gl_mr', []),
    ('REVIEWED_MR', 'REVIEWED_MR_gl_user_to_gl_mr.parquet', 'gl_user', 'gl_mr', [
        ('state', 'String', False),
        ('created_at', 'DateTime', True),
        ('updated_at', 'DateTime', True),
    ]),
    ('LINKED_TO', 'gl_issue_to_gl_issue_relationships.parquet', 'gl_issue', 'gl_issue', [
        ('link_type', 'String', False),
    ]),
    ('CLOSES', 'gl_mr_to_gl_issue_relationships.parquet', 'gl_mr', 'gl_issue', []),
    ('ISSUE_IN_PROJECT', 'gl_issue_to_gl_project_relationships.parquet', 'gl_issue', 'gl_project', []),
    ('MR_TO_PROJECT', 'gl_mr_to_gl_project_relationships.parquet', 'gl_mr', 'gl_project', []),
    ('HAS_BRANCH', 'gl_project_to_gl_branch_relationships.parquet', 'gl_project', 'gl_branch', []),
    ('SOURCE_BRANCH', 'SOURCE_BRANCH_gl_mr_to_gl_branch.parquet', 'gl_mr', 'gl_branch', []),
    ('TARGET_BRANCH', 'TARGET_BRANCH_gl_mr_to_gl_branch.parquet', 'gl_mr', 'gl_branch', []),
    ('PUSHED_TO_BRANCH', 'PUSHED_TO_BRANCH_gl_user_to_gl_branch.parquet', 'gl_user', 'gl_branch', [
        ('push_event_id', 'Int64', False),
        ('pushed_at', 'DateTime', True),
        ('commit_count', 'Int64', True),
    ]),
    ('EPIC_TO_GROUP', 'gl_epic_to_gl_group_relationships.parquet', 'gl_epic', 'gl_group', []),
    ('PARENT_EPIC', 'gl_epic_to_gl_epic_relationships.parquet', 'gl_epic', 'gl_epic', []),
    ('EPIC_HAS_ISSUE', 'gl_epic_to_gl_issue_relationships.parquet', 'gl_epic', 'gl_issue', []),
    ('RELATED_EPIC', 'RELATED_EPIC_gl_epic_to_gl_epic.parquet', 'gl_epic', 'gl_epic', [
        ('link_type', 'String', False),
    ]),
    ('HAS_DESCRIPTION_ISSUE', 'gl_issue_to_gl_issue_description_relationships.parquet', 'gl_issue', 'gl_issue_description', []),
    ('HAS_DESCRIPTION_MR', 'gl_mr_to_gl_mr_description_relationships.parquet', 'gl_mr', 'gl_mr_description', []),
    ('HAS_DESCRIPTION_EPIC', 'gl_epic_to_gl_epic_description_relationships.parquet', 'gl_epic', 'gl_epic_description', []),
    ('NOTE_ON_ISSUE', 'NOTE_ON_gl_issue_note_to_gl_issue.parquet', 'gl_issue_note', 'gl_issue', []),
    ('NOTE_ON_MR', 'NOTE_ON_gl_mr_note_to_gl_mr.parquet', 'gl_mr_note', 'gl_mr', []),
    ('AUTHORED_ISSUE_NOTE', 'AUTHORED_gl_user_to_gl_issue_note.parquet', 'gl_user', 'gl_issue_note', []),
    ('AUTHORED_MR_NOTE', 'AUTHORED_gl_user_to_gl_mr_note.parquet', 'gl_user', 'gl_mr_note', []),
    ('AUTHORED_EPIC', 'AUTHORED_EPIC_gl_user_to_gl_epic.parquet', 'gl_user', 'gl_epic', []),
    ('ASSIGNED_TO_EPIC', 'ASSIGNED_TO_EPIC_gl_user_to_gl_epic.parquet', 'gl_user', 'gl_epic', []),
    # CI Relationships
    ('PIPELINE_TO_PROJECT', 'gl_ci_pipeline_to_gl_project_relationships.parquet', 'gl_ci_pipeline', 'gl_project', []),
    ('PIPELINE_TRIGGERED_BY', 'gl_ci_pipeline_to_gl_user_relationships.parquet', 'gl_ci_pipeline', 'gl_user', []),
    ('PIPELINE_FOR_MR', 'gl_ci_pipeline_to_gl_mr_relationships.parquet', 'gl_ci_pipeline', 'gl_mr', []),
    ('PIPELINE_HAS_STAGE', 'gl_ci_pipeline_to_gl_ci_stage_relationships.parquet', 'gl_ci_pipeline', 'gl_ci_stage', []),
    ('STAGE_HAS_JOB', 'gl_ci_stage_to_gl_ci_job_relationships.parquet', 'gl_ci_stage', 'gl_ci_job', []),
    ('JOB_TO_PIPELINE', 'gl_ci_job_to_gl_ci_pipeline_relationships.parquet', 'gl_ci_job', 'gl_ci_pipeline', []),
    ('JOB_RAN_ON_RUNNER', 'gl_ci_job_to_gl_ci_runner_relationships.parquet', 'gl_ci_job', 'gl_ci_runner', []),
    ('JOB_RAN_ON_MACHINE', 'gl_ci_job_to_gl_ci_runner_machine_relationships.parquet', 'gl_ci_job', 'gl_ci_runner_machine', []),
    ('MACHINE_FOR_RUNNER', 'gl_ci_runner_machine_to_gl_ci_runner_relationships.parquet', 'gl_ci_runner_machine', 'gl_ci_runner', []),
    ('RUNNER_SCOPED_TO_PROJECT', 'gl_ci_runner_to_gl_project_relationships.parquet', 'gl_ci_runner', 'gl_project', []),
    ('RUNNER_SCOPED_TO_GROUP', 'gl_ci_runner_to_gl_group_relationships.parquet', 'gl_ci_runner', 'gl_group', []),
    ('PIPELINE_HAS_VARIABLE', 'gl_ci_pipeline_to_gl_ci_pipeline_variable_relationships.parquet', 'gl_ci_pipeline', 'gl_ci_pipeline_variable', []),
    ('JOB_RUNNING_ON', 'JOB_RUNNING_ON_gl_ci_job_to_gl_ci_runner.parquet', 'gl_ci_job', 'gl_ci_runner', [
        ('runner_type', 'String', True),
        ('started_at', 'DateTime', True),
    ]),
    # Vulnerability Relationships
    ('VULNERABILITY_IN_PROJECT', 'gl_vulnerability_to_gl_project_relationships.parquet', 'gl_vulnerability', 'gl_project', []),
    ('VULNERABILITY_AUTHORED_BY', 'gl_vulnerability_to_gl_user_relationships.parquet', 'gl_vulnerability', 'gl_user', []),
    ('VULNERABILITY_RESOLVED_BY', 'VULNERABILITY_RESOLVED_BY_gl_vulnerability_to_gl_user.parquet', 'gl_vulnerability', 'gl_user', []),
    ('VULNERABILITY_CONFIRMED_BY', 'VULNERABILITY_CONFIRMED_BY_gl_vulnerability_to_gl_user.parquet', 'gl_vulnerability', 'gl_user', []),
    ('VULNERABILITY_DISMISSED_BY', 'VULNERABILITY_DISMISSED_BY_gl_vulnerability_to_gl_user.parquet', 'gl_vulnerability', 'gl_user', []),
    ('VULNERABILITY_HAS_FINDING', 'gl_vulnerability_to_gl_vulnerability_finding_relationships.parquet', 'gl_vulnerability', 'gl_vulnerability_finding', []),
    ('FINDING_DETECTED_BY', 'gl_vulnerability_finding_to_gl_vulnerability_scanner_relationships.parquet', 'gl_vulnerability_finding', 'gl_vulnerability_scanner', []),
    ('FINDING_PRIMARY_IDENTIFIER', 'gl_vulnerability_finding_to_gl_vulnerability_identifier_relationships.parquet', 'gl_vulnerability_finding', 'gl_vulnerability_identifier', []),
    ('FINDING_INITIAL_PIPELINE', 'FINDING_INITIAL_PIPELINE_gl_vulnerability_finding_to_gl_ci_pipeline.parquet', 'gl_vulnerability_finding', 'gl_ci_pipeline', []),
    ('FINDING_LATEST_PIPELINE', 'FINDING_LATEST_PIPELINE_gl_vulnerability_finding_to_gl_ci_pipeline.parquet', 'gl_vulnerability_finding', 'gl_ci_pipeline', []),
    ('VULNERABILITY_HAS_FEEDBACK', 'VULNERABILITY_HAS_FEEDBACK_gl_vulnerability_to_gl_vulnerability_feedback.parquet', 'gl_vulnerability', 'gl_vulnerability_feedback', []),
    ('FEEDBACK_AUTHORED_BY', 'gl_vulnerability_feedback_to_gl_user_relationships.parquet', 'gl_vulnerability_feedback', 'gl_user', []),
    ('FEEDBACK_RECORDED_IN', 'FEEDBACK_RECORDED_IN_gl_vulnerability_feedback_to_gl_ci_pipeline.parquet', 'gl_vulnerability_feedback', 'gl_ci_pipeline', []),
    ('FEEDBACK_LINKS_ISSUE', 'gl_vulnerability_feedback_to_gl_issue_relationships.parquet', 'gl_vulnerability_feedback', 'gl_issue', []),
    ('FEEDBACK_LINKS_MR', 'gl_vulnerability_feedback_to_gl_mr_relationships.parquet', 'gl_vulnerability_feedback', 'gl_mr', []),
    ('VULNERABILITY_LINKED_MR', 'VULNERABILITY_LINKED_MR_gl_vulnerability_to_gl_mr.parquet', 'gl_vulnerability', 'gl_mr', [
        ('created_at', 'DateTime', True),
        ('updated_at', 'DateTime', True),
    ]),
    ('VULNERABILITY_LINKED_ISSUE', 'VULNERABILITY_LINKED_ISSUE_gl_vulnerability_to_gl_issue.parquet', 'gl_vulnerability', 'gl_issue', [
        ('link_type', 'String', True),
        ('created_at', 'DateTime', True),
        ('updated_at', 'DateTime', True),
    ]),
]


class DataModelSchemaLoader:
    def __init__(self, parquet_dir: str, host: str = "localhost", port: int = 8123):
        self.parquet_dir = parquet_dir
        self.base_url = f"http://{host}:{port}"
        self.database = "namespace_graph"

    def execute_query(self, query: str, database: str = None) -> str:
        """Execute a ClickHouse query via HTTP interface."""
        db = database or self.database
        url = f"{self.base_url}/?database={db}"

        try:
            req = urllib.request.Request(url, data=query.encode('utf-8'), method='POST')
            with urllib.request.urlopen(req) as response:
                return response.read().decode('utf-8')
        except urllib.error.HTTPError as e:
            error_msg = e.read().decode('utf-8')
            print(f"Error executing query: {error_msg}")
            print(f"Query: {query[:500]}...")
            raise

    def create_database(self):
        """Create the namespace_graph database."""
        print(f"\nCreating database {self.database}...")
        query = f"CREATE DATABASE IF NOT EXISTS {self.database}"
        self.execute_query(query, database="default")
        print(f"✓ Database {self.database} ready")

    def drop_all_tables(self):
        """Drop all existing node and relationship tables."""
        print("\nDropping existing tables...")

        # Drop all relationship tables first (they may have dependencies on node tables)
        print("  Dropping relationship tables...")
        for rel_name, _, _, _, _ in RELATIONSHIP_TABLES:
            try:
                query = f"DROP TABLE IF EXISTS {self.database}.{rel_name}"
                self.execute_query(query)
                print(f"    ✓ Dropped {rel_name}")
            except Exception as e:
                print(f"    ⚠ Warning: Could not drop {rel_name}: {e}")

        # Drop all node tables
        print("  Dropping node tables...")
        for table_name in NODE_TABLES.keys():
            try:
                query = f"DROP TABLE IF EXISTS {self.database}.{table_name}"
                self.execute_query(query)
                print(f"    ✓ Dropped {table_name}")
            except Exception as e:
                print(f"    ⚠ Warning: Could not drop {table_name}: {e}")

        print("✓ All tables dropped")

    def create_node_table(self, table_name: str, table_schema: Dict):
        """Create a node table based on data_model.rs schema."""
        columns = table_schema['columns']
        primary_key = table_schema['primary_key']

        col_defs = []
        for col_name, col_type, nullable in columns:
            if nullable and col_type != 'UInt8':  # UInt8 (booleans) typically not nullable
                col_def = f"{col_name} Nullable({col_type})"
            else:
                col_def = f"{col_name} {col_type}"
            col_defs.append(col_def)

        col_defs_str = ',\n            '.join(col_defs)
        create_sql = f"""
        CREATE TABLE {table_name} (
            {col_defs_str}
        ) ENGINE = MergeTree()
        PRIMARY KEY ({primary_key})
        """

        self.execute_query(create_sql)
        print(f"  ✓ Created {table_name}")

    def create_relationship_table(self, rel_name: str, from_table: str, to_table: str, extra_cols: List):
        """Create a relationship table."""
        # Build column definitions
        col_defs = [
            f"from_{from_table} Int64",
            f"to_{to_table} Int64"
        ]

        # Add extra columns
        for col_name, col_type, nullable in extra_cols:
            if nullable:
                col_def = f"{col_name} Nullable({col_type})"
            else:
                col_def = f"{col_name} {col_type}"
            col_defs.append(col_def)

        col_defs_str = ',\n            '.join(col_defs)
        create_sql = f"""
        CREATE TABLE {rel_name} (
            {col_defs_str}
        ) ENGINE = MergeTree()
        PRIMARY KEY (from_{from_table}, to_{to_table})
        """

        self.execute_query(create_sql)
        print(f"  ✓ Created {rel_name}")

    def escape_string(self, s) -> str:
        """Escape string for SQL."""
        if s is None or (isinstance(s, float) and pd.isna(s)):
            return 'NULL'
        s_str = str(s)
        return s_str.replace("\\", "\\\\").replace("'", "\\'").replace("\n", "\\n")

    def format_value(self, value, col_type: str) -> str:
        """Format a value for ClickHouse SQL."""
        # Handle NULL
        if value is None or (isinstance(value, float) and pd.isna(value)):
            if 'Nullable' in col_type:
                return 'NULL'
            else:
                # Non-nullable - use default
                if 'String' in col_type:
                    return "''"
                elif 'Int' in col_type or 'UInt' in col_type:
                    return '0'
                elif 'Float' in col_type:
                    return '0.0'
                elif 'DateTime' in col_type:
                    return "'1970-01-01 00:00:00'"
                else:
                    return 'NULL'

        # Handle by type
        if 'String' in col_type:
            return f"'{self.escape_string(value)}'"
        elif 'DateTime' in col_type:
            # Truncate microseconds
            dt_str = str(value)
            if '.' in dt_str:
                dt_str = dt_str.split('.')[0]
            return f"'{dt_str}'"
        elif 'UInt8' in col_type:
            # Convert boolean to 0/1
            if isinstance(value, bool):
                return '1' if value else '0'
            return '1' if value else '0'
        elif 'Int' in col_type or 'UInt' in col_type:
            return str(int(value))
        elif 'Float' in col_type:
            return str(float(value))
        else:
            return f"'{self.escape_string(value)}'"

    def load_node_data(self, table_name: str, table_schema: Dict):
        """Load data into a node table."""
        parquet_file = table_schema['parquet_file']
        filepath = os.path.join(self.parquet_dir, parquet_file)

        if not os.path.exists(filepath):
            print(f"  ! {parquet_file} not found, skipping")
            return

        table = pq.read_table(filepath)
        df = table.to_pandas()

        if len(df) == 0:
            print(f"  ✓ {table_name}: 0 rows (empty)")
            return

        # Build INSERT query
        values = []
        for _, row in df.iterrows():
            row_values = []
            for col_name, col_type, nullable in table_schema['columns']:
                if col_name in row:
                    value = row[col_name]
                    formatted = self.format_value(value, f"{'Nullable(' if nullable else ''}{col_type}{')'  if nullable else ''}")
                    row_values.append(formatted)
                else:
                    # Column not in parquet, use default
                    row_values.append('NULL' if nullable else '0')
            values.append(f"({', '.join(row_values)})")

        # Insert in batches
        batch_size = 1000
        for i in range(0, len(values), batch_size):
            batch = values[i:i+batch_size]
            query = f"INSERT INTO {table_name} VALUES {', '.join(batch)}"
            self.execute_query(query)

        print(f"  ✓ {table_name}: {len(df)} rows loaded")

    def load_relationship_data(self, rel_name: str, parquet_file: str, from_table: str,
                              to_table: str, extra_cols: List):
        """Load data into a relationship table."""
        filepath = os.path.join(self.parquet_dir, parquet_file)

        if not os.path.exists(filepath):
            print(f"  ! {parquet_file} not found, skipping {rel_name}")
            return

        table = pq.read_table(filepath)
        df = table.to_pandas()

        if len(df) == 0:
            print(f"  ✓ {rel_name}: 0 rows (empty)")
            return

        # Build INSERT query
        values = []
        for _, row in df.iterrows():
            row_values = []

            # Add source_id and target_id
            source_id = row.get('source_id', row.get('from_id'))
            target_id = row.get('target_id', row.get('to_id'))
            row_values.append(str(int(source_id)))
            row_values.append(str(int(target_id)))

            # Add extra columns
            for col_name, col_type, nullable in extra_cols:
                if col_name in row:
                    value = row[col_name]
                    formatted = self.format_value(value, f"{'Nullable(' if nullable else ''}{col_type}{')'  if nullable else ''}")
                    row_values.append(formatted)
                else:
                    row_values.append('NULL' if nullable else "'unknown'")

            values.append(f"({', '.join(row_values)})")

        # Insert in batches
        batch_size = 1000
        for i in range(0, len(values), batch_size):
            batch = values[i:i+batch_size]
            query = f"INSERT INTO {rel_name} VALUES {', '.join(batch)}"
            self.execute_query(query)

        print(f"  ✓ {rel_name}: {len(df)} rows loaded")

    def load_all(self):
        """Run the complete loading process."""
        print("=" * 80)
        print("Loading Data with data_model.rs Schema")
        print("=" * 80)
        print(f"Parquet directory: {self.parquet_dir}")

        self.create_database()
        self.drop_all_tables()  # Clean slate before loading

        # Create node tables
        print("\nCreating node tables...")
        for table_name, table_schema in NODE_TABLES.items():
            self.create_node_table(table_name, table_schema)

        # Create relationship tables
        print("\nCreating relationship tables...")
        for rel_name, parquet_file, from_table, to_table, extra_cols in RELATIONSHIP_TABLES:
            self.create_relationship_table(rel_name, from_table, to_table, extra_cols)

        # Load node data
        print("\nLoading node data...")
        for table_name, table_schema in NODE_TABLES.items():
            self.load_node_data(table_name, table_schema)

        # Load relationship data
        print("\nLoading relationship data...")
        for rel_name, parquet_file, from_table, to_table, extra_cols in RELATIONSHIP_TABLES:
            self.load_relationship_data(rel_name, parquet_file, from_table, to_table, extra_cols)

        print("\n" + "=" * 80)
        print("✓ Loading complete!")
        print("=" * 80)


def main():
    parser = argparse.ArgumentParser(description='Load data with data_model.rs schema')
    parser.add_argument('--parquet-dir', default='tmp/big_data',
                       help='Directory containing parquet files')
    parser.add_argument('--host', default='localhost', help='ClickHouse host')
    parser.add_argument('--port', type=int, default=8123, help='ClickHouse HTTP port')

    args = parser.parse_args()

    if not os.path.exists(args.parquet_dir):
        print(f"Error: Parquet directory not found: {args.parquet_dir}")
        return 1

    loader = DataModelSchemaLoader(
        parquet_dir=args.parquet_dir,
        host=args.host,
        port=args.port
    )
    loader.load_all()
    return 0


if __name__ == '__main__':
    exit(main())
