from src.utils import TomlConfig

import plotly.graph_objects as go
from plotly.subplots import make_subplots
from src.cross_run_analysis.analysis import CrossRunMetadata, analyze_cross_run
import base64
import os

def create_gitlab_font_css():
    """Create CSS with embedded GitLab fonts"""
    font_dir = os.path.join(os.path.dirname(__file__), '..', '..', 'assets', 'fonts')
    
    def encode_font(font_path):
        """Encode font file to base64"""
        if os.path.exists(font_path):
            with open(font_path, 'rb') as font_file:
                return base64.b64encode(font_file.read()).decode()
        return None
        
    # Encode GitLab fonts
    gitlab_sans = encode_font(os.path.join(font_dir, 'GitLabSans.otf'))
    gitlab_sans_italic = encode_font(os.path.join(font_dir, 'GitLabSans-Italic.otf'))
    gitlab_mono = encode_font(os.path.join(font_dir, 'GitLabMono.ttf'))
    gitlab_mono_italic = encode_font(os.path.join(font_dir, 'GitLabMono-Italic.ttf'))
    
    css_parts = ['<style>']
    
    # GitLab Sans Regular
    if gitlab_sans:
        css_parts.append(f"""
        @font-face {{
            font-family: 'GitLab Sans';
            src: url(data:font/opentype;charset=utf-8;base64,{gitlab_sans}) format('opentype');
            font-weight: normal;
            font-style: normal;
            font-display: swap;
        }}""")
    
    # GitLab Sans Italic
    if gitlab_sans_italic:
        css_parts.append(f"""
        @font-face {{
            font-family: 'GitLab Sans';
            src: url(data:font/opentype;charset=utf-8;base64,{gitlab_sans_italic}) format('opentype');
            font-weight: normal;
            font-style: italic;
            font-display: swap;
        }}""")
    
    # GitLab Mono Regular
    if gitlab_mono:
        css_parts.append(f"""
        @font-face {{
            font-family: 'GitLab Mono';
            src: url(data:font/truetype;charset=utf-8;base64,{gitlab_mono}) format('truetype');
            font-weight: normal;
            font-style: normal;
            font-display: swap;
        }}""")
    
    # GitLab Mono Italic
    if gitlab_mono_italic:
        css_parts.append(f"""
        @font-face {{
            font-family: 'GitLab Mono';
            src: url(data:font/truetype;charset=utf-8;base64,{gitlab_mono_italic}) format('truetype');
            font-weight: normal;
            font-style: italic;
            font-display: swap;
        }}""")
    
    css_parts.append('</style>')
    return '\n'.join(css_parts)


def plot_cross_run_results(cross_run_metadata: dict[str, CrossRunMetadata]):
    """Plot cross run results showing pass rates for each run"""
    
    # Extract and sort data by pass rate (descending)
    data_tuples = [(key, metadata.pass_rate, metadata.avg_duration_in_minutes) 
                   for key, metadata in cross_run_metadata.items()]
    data_tuples.sort(key=lambda x: x[1], reverse=False)  # Sort by pass rate descending
    
    run_names_raw = [item[0] for item in data_tuples]
    pass_rates = [item[1] for item in data_tuples]
    durations = [item[2] for item in data_tuples]

    name_map = {
        "baseline": "Grep Tools",
        "pipeline_run_gkg_only": "GKG Only",
        "pipeline_run_baseline_with_gkg": "GKG + Grep Tools"
    }
    run_names = [name_map[name] for name in run_names_raw]

    # Create figure
    fig = go.Figure()

    # Scale duration to match the visual proportions
    # Find max duration to normalize the scale
    max_duration = max(durations)
    # Scale durations to be proportional (normalize to max pass rate for visual balance)
    max_pass_rate = max(pass_rates)
    duration_scale_factor = max_pass_rate / max_duration * 0.6  # 0.6 to keep durations reasonable
    
    # Bottom bars represent duration (scaled)
    without_thinking = [duration * duration_scale_factor for duration in durations]
    # Top bars represent the remaining pass rate
    with_thinking = [pass_rate - duration_scaled for pass_rate, duration_scaled in zip(pass_rates, without_thinking)]
    
    # Add "Without thinking" bars (bottom layer)
    for i, (name, rate) in enumerate(zip(run_names, without_thinking)):
        if name == "GKG":
            # Solid color for GKG
            marker_style = dict(
                color='#FCA326',  # Pastel orange
                line=dict(width=0)
            )
        else:
            # Hollow with border for Baseline Tools and GKG + Baseline Tools
            marker_style = dict(
                color='#FCA326',
                line=dict(color='#FCA326', width=2)  # Pastel orange border
            )
        
        fig.add_trace(go.Bar(
            x=[name],
            y=[rate],
            name='Average Completion Time per Problem' if i == 0 else '',
            marker=marker_style,
            showlegend=True if i == 0 else False,
            legendgroup='without'
        ))
    
    # Add "With thinking" bars (top layer)
    for i, (name, rate) in enumerate(zip(run_names, with_thinking)):
        if name == "GKG":
            # Solid orange for GKG top layer
            marker_style = dict(
                color='#FC6D26',  # Solid orange
                line=dict(width=0)
            )
        else:
            # Hollow with border for Baseline Tools and GKG + Baseline Tools
            marker_style = dict(
                color='#FC6D26',
                line=dict(color='#FC6D26', width=2)  # Solid orange border
            )
        
        fig.add_trace(go.Bar(
            x=[name],
            y=[rate],
            name='SWE-Bench Score' if i == 0 else '',
            marker=marker_style,
            showlegend=True if i == 0 else False,
            legendgroup='with'
        ))
    
    # Add total percentage labels on top
    for i, (name, total_rate) in enumerate(zip(run_names, pass_rates)):
        fig.add_annotation(
            x=name,
            y=total_rate + 2.5,
            text=f'{total_rate:.1f}%',
            showarrow=False,
            font=dict(color='white', size=84, family='GitLab Sans, Arial, sans-serif', weight='bold')
        )
    
    # Add duration labels on top of pastel bars (bottom layer)
    for i, (name, pastel_rate, duration) in enumerate(zip(run_names, without_thinking, durations)):
        fig.add_annotation(
            x=name,
            y=pastel_rate + 1.5,
            text=f'{duration:.1f} min',
            showarrow=False,
            font=dict(color='#171321', size=63, family='GitLab Sans, Arial, sans-serif', weight=600)
        )

    # Update layout with improved styling
    fig.update_layout(
        title={
            'text': 'SWE-Bench-Lite<br><span style="font-size: 67px; font-weight: 400;">Dev Split, No Shell Access, No LSP Context, No Embeddings</span>',
            'font': {'size': 101, 'family': 'GitLab Sans, Arial, sans-serif', 'color': 'white', 'weight': 600},
            'x': 0.155,
            'y': 0.9
        },
        barmode='stack',
        barcornerradius=105,
        legend=dict(
            orientation="h",
            yanchor="top",
            y=1.1,
            xanchor="left",
            x=0,
            xref="paper",
            font=dict(size=50, family='GitLab Sans, Arial, sans-serif', color='white'),
            bgcolor='rgba(255,255,255,0)',
            borderwidth=0,
            itemwidth=150,
            # itemsizing='constant'
        ),
        yaxis=dict(
            title='Accuracy (%), pass@1',
            title_font=dict(size=76, family='GitLab Sans, Arial, sans-serif', color='white', weight=500),
            title_standoff=75,
            showticklabels=False,
            showgrid=False,
            zeroline=False,
            range=[0, max(pass_rates) * 1.1],  # Add more vertical padding between bars and title
        ),
        xaxis=dict(
            tickfont=dict(size=67, family='GitLab Sans, Arial, sans-serif', color='white'),
            showgrid=False,
        ),
        font=dict(size=50, family='GitLab Sans, Arial, sans-serif'),
        plot_bgcolor='#171321',
        paper_bgcolor='#171321',
        width=3840,
        height=2160,
        margin=dict(l=504, r=168, t=504, b=504)  # Extra left margin to match reference style
    )

    # Generate GitLab fonts CSS
    gitlab_css = create_gitlab_font_css()
    
    # Show with embedded fonts by temporarily writing HTML and opening
    import tempfile
    import webbrowser
    import os
    
    # Create HTML with embedded fonts
    html_content = fig.to_html(include_plotlyjs=True)
    html_with_fonts = gitlab_css + html_content
    
    # For fig.show() - create temp file and open in browser
    with tempfile.NamedTemporaryFile(mode='w', suffix='.html', delete=False, encoding='utf-8') as temp_file:
        temp_file.write(html_with_fonts)
        temp_path = temp_file.name
    
    # Open in browser (this replaces fig.show())
    webbrowser.open(f'file://{os.path.abspath(temp_path)}')
    
    # Export high-resolution PNG
    try:
        output_path = "swebench_chart_4k.png"
        fig.write_image(output_path, width=3840, height=2160, scale=1)
        print(f"High-resolution chart saved to: {output_path}")
    except Exception as e:
        print(f"Note: To save high-res images, install kaleido: pip install kaleido")
        print(f"Error: {e}")
    
    print("Cross run chart opened with embedded GitLab fonts!")
    print(f"Chart shows {len(run_names)} runs with pass rates ranging from {min(pass_rates):.1f}% to {max(pass_rates):.1f}%")


def test_plot():
    """Original test plot function"""
    # Create figure
    fig = go.Figure()

    # Add bars
    models = ['Grep Tools', 'GKG Only', 'GKG + Grep Tools']
    without_thinking = [52.8, 69.1, 30.8]
    with_thinking = [22.1, 0, 0]  # 74.9 - 52.8

    # Add stacked bars with rounded corners and better styling
    fig.add_trace(go.Bar(
        name='Without thinking',
        x=models,
        y=without_thinking,
        marker=dict(
            color='#E8B4CB',
            line=dict(width=0),  # Remove borders for cleaner look
        ),
        text=[f'{val:.1f}' for val in without_thinking],
        textposition='inside',
        textfont=dict(color='white', size=12, family='GitLab Sans, Arial, sans-serif')
    ))

    fig.add_trace(go.Bar(
        name='With thinking',
        x=models,
        y=with_thinking,
        marker=dict(
            color='#D171A3',
            line=dict(width=0),
        ),
        text=[f'{val:.1f}' if val > 0 else '' for val in with_thinking],
        textposition='inside',
        textfont=dict(color='white', size=12, family='GitLab Sans, Arial, sans-serif')
    ))

    # Update layout with improved styling
    fig.update_layout(
        title={
            'text': 'SWE-Bench-Lite (split: dev)',
            'font': {'size': 20, 'family': 'GitLab Sans, Arial, sans-serif', 'color': '#2E2E2E'},
            'x': 0.1,
            'y': 0.95
        },
        yaxis=dict(
            title='Accuracy (%), pass@1',
            title_font=dict(size=14, family='GitLab Sans, Arial, sans-serif', color='#2E2E2E'),
            tickfont=dict(size=12, family='GitLab Sans, Arial, sans-serif', color='#2E2E2E'),
            gridcolor='#E8E8E8',
            gridwidth=1,
            showgrid=True,
            zeroline=False
        ),
        xaxis=dict(
            tickfont=dict(size=12, family='GitLab Sans, Arial, sans-serif', color='#2E2E2E'),
            showgrid=False
        ),
        barmode='stack',
        barcornerradius=15,
        font=dict(size=12, family='GitLab Sans, Arial, sans-serif'),
        plot_bgcolor='white',
        paper_bgcolor='white',
        width=800,
        height=600,
        legend=dict(
            orientation="h",
            yanchor="bottom",
            y=1.02,
            xanchor="right",
            x=1,
            font=dict(size=12, family='GitLab Sans, Arial, sans-serif'),
            bgcolor='rgba(255,255,255,0.8)',
            bordercolor='rgba(0,0,0,0.2)',
            borderwidth=1
        ),
        margin=dict(l=60, r=40, t=120, b=60)
    )

    # Add total value annotations with better styling
    for i, model in enumerate(models):
        total = without_thinking[i] + with_thinking[i]
        if total > 0:
            fig.add_annotation(
                x=model,
                y=total + 2,
                text=f'{total:.1f}',
                showarrow=False,
                font=dict(size=14, color='#2E2E2E', family='GitLab Sans, Arial, sans-serif'),
                bgcolor='white',
                bordercolor='#E8E8E8',
                borderwidth=1
            )

    # Generate GitLab fonts CSS
    gitlab_css = create_gitlab_font_css()
    
    # Show with embedded fonts by temporarily writing HTML and opening
    import tempfile
    import webbrowser
    import os
    
    # Create HTML with embedded fonts
    html_content = fig.to_html(include_plotlyjs=True)
    html_with_fonts = gitlab_css + html_content
    
    # For fig.show() - create temp file and open in browser
    with tempfile.NamedTemporaryFile(mode='w', suffix='.html', delete=False, encoding='utf-8') as temp_file:
        temp_file.write(html_with_fonts)
        temp_path = temp_file.name
    
    # Open in browser (this replaces fig.show())
    webbrowser.open(f'file://{os.path.abspath(temp_path)}')
    
    print("Chart opened with embedded GitLab fonts!")
    print("Saved to: academic_chart.html (with embedded fonts)")

def test_cross_run_plot(cross_run_metadata: dict[str, CrossRunMetadata]):
    """Test the cross run plotting function with actual data"""
    plot_cross_run_results(cross_run_metadata)
